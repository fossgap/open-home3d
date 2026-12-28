#!/usr/bin/env python3
"""Exercise the actual chat client against a loopback fixture. No account or model required."""

import argparse
import json
import os
import subprocess as sp
import tempfile
from pathlib import Path

from chat_fixture import KEY, MODEL, READ, WRITE, Provider


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory() as work, Provider() as provider:
        root = Path(work)
        home = root / "provider-file-secret.oh3d"
        env = {
            "HOME": work,
            "PATH": os.environ["PATH"],
            "XDG_CONFIG_HOME": work,
            "LANG": "C.UTF-8",
            **provider.environment(),
        }

        def cli(*args, error=None, settings=None):
            p = sp.run(
                [binary, *args], check=False, env=settings or env, capture_output=True, text=True, timeout=30
            )
            assert KEY not in p.stderr + p.stdout and "private response text" not in p.stderr
            if error:
                assert p.returncode and error in p.stderr and not p.stdout, (args, p.stderr, p.stdout)
            else:
                assert not p.returncode, (args, p.stderr)
                return p.stdout.strip()

        cli("example", home)
        original = home.read_bytes()

        def chat(prompt, **kwargs):
            result = cli("chat", home, prompt, **kwargs)
            assert home.read_bytes() == original
            if result:
                data = json.loads(result)
                assert data["applied"] is False
                return data

        assert json.loads(cli("models")) == [MODEL, "other-model"] and provider.listed == 1
        advice = chat("advice")
        assert "27.05 m²" in advice["text"] and advice["commands"] is None
        assert advice["calls"] == 4 and advice["tokens"] == 74
        assert {t["name"] for t in advice["tools"]} == {"get_project", "inspect_objects", "get_estimate", "list_catalog"}
        assert {t["function"]["name"] for t in provider.requests[-1]["tools"]} == READ | WRITE
        assert "27.05 m²" in cli("consult", home, "read")
        assert {t["function"]["name"] for t in provider.requests[-1]["tools"]} == READ
        cli("consult", home, "read only edit", error="unavailable")
        assert "fresh" in chat("plain json")["text"]
        assert chat("raw text")["commands"] is None
        assert chat("forbidden")["commands"] is None
        cli("interpret", home, "advice", error="no proposed edits")
        print("Discovery, UTF-8 streaming, JSON fallback, privacy and read-only tools passed.", flush=True)

        edits = chat("multi")["commands"]
        assert [e["op"] for e in edits] == ["move", "rename"]
        assert json.loads(cli("interpret", home, "multi")) == edits
        edit_file = root / "commands.json"
        edit_file.write_text(json.dumps(edits))
        changed = root / "reviewed.oh3d"
        cli("apply", home, edit_file, changed)
        assert json.loads(cli("check", changed))["revision"] != json.loads(cli("check", home))["revision"]
        assert chat("replace")["commands"] == edits[1:]
        plant = chat("add a plant to the bedroom")
        assert plant["commands"][0]["kind"] == "plant"
        kitchen = chat("kitchen")
        assert any(c.get("kind") == "island" for c in kitchen["commands"])
        repaired = chat("repair")
        assert [t["ok"] for t in repaired["tools"]] == [False, True]
        assert repaired["commands"][0]["name"] == "Studio"
        print(
            "Atomic preview, append, replace, recovery, typed layouts and explicit apply passed.", flush=True
        )

        for prompt, error in [
            ("bad edit", "failed validation"),
            ("partial", "failed validation"),
            ("limit", "limit reached"),
            ("unavailable", "unavailable"),
            ("redirect", "Redirect blocked"),
            ("invalid", "invalid chat response"),
            ("truncated", "stopped early"),
            ("filtered", "declined"),
            ("too large", "too large"),
            ("loop", "repeated the same tool calls"),
        ]:
            chat(prompt, error=error)
        chat("read", settings={**env, "OH3D_AI_API_KEY": "wrong"}, error="Access denied")
        for base in ["http://example.test/v1", "https://key@server/v1", "https://server/v1?key=private"]:
            cli(
                "models",
                settings={**env, "OH3D_AI_BASE_URL": base},
                error="URL" if base.startswith("https:") else "HTTPS",
            )
        assert json.loads(
            cli("models", settings={**env, "OH3D_AI_BASE_URL": provider.base + "/chat/completions/"})
        )
        print(
            "Invalid edits, truncated streams, bounded tool loops, errors and credential isolation passed.",
            flush=True,
        )

        responses_env = {**env, "OH3D_AI_API": "responses"}
        reply = chat("rename", settings=responses_env)
        assert reply["text"] == "The reading room is ready to preview." and reply["tokens"] == 24
        assert reply["commands"] == [{"op": "rename", "id": 20, "name": "Reading room"}]
        chat("incomplete", settings=responses_env, error="stopped early")
        print(
            "Stateless Responses calls, private reasoning and incomplete-stream rejection passed.", flush=True
        )

        blank = root / "blank.oh3d"
        cli("example", blank, "--blank")
        untouched = blank.read_bytes()
        proposal = json.loads(cli("chat", blank, "long turn"))
        assert proposal["calls"] == 18 and not proposal["incomplete"] and not proposal["applied"]
        assert proposal["tools"][-1] == {"name": "create_apartment", "ok": True}
        edit_file.write_text(json.dumps(proposal["commands"]))
        apartment = root / "apartment.oh3d"
        cli("apply", blank, edit_file, apartment)
        floor = json.loads(cli("check", apartment))["levels"][0]
        assert floor["rooms"] == 6 and floor["items"] >= 32 and floor["openings"] == 12
        assert abs(floor["area_m2"] - 65) < 0.02
        parallel = json.loads(cli("chat", blank, "parallel floor"))
        assert parallel["calls"] == 18 and not parallel["incomplete"] and len(parallel["commands"]) == 64
        for reason, count in (("reply budget", 36), ("call budget", 65)):
            limited = json.loads(cli("chat", blank, reason))
            assert limited["incomplete"] and not limited["applied"] and limited["calls"] == count
            assert len(limited["commands"]) == 64
        partial = chat("stall after edit")
        assert partial["incomplete"] and len(partial["commands"]) == 1
        assert not partial["applied"] and partial["calls"] == 4
        chat("stalled rejection", error="failed validation")
        chat("disconnect after rejection", error="failed validation")
        kept = chat("disconnect after edit")
        assert kept["calls"] == 1 and kept["incomplete"] and "interrupted" in kept["text"]
        assert kept["commands"] == [{"op": "rename", "id": 20, "name": "Den"}]
        cli("interpret", home, "disconnect after edit", error="partial proposal")
        cli("interpret", home, "stall after edit", error="partial proposal")
        print("18-call apartment, loop detection, incomplete reviews and rejected drafts passed.", flush=True)

        diagram = root / "private-diagram.png"
        cli("export", apartment, diagram, "--width", "1440")
        with diagram.open("ab") as stream:
            stream.write(b"private-metadata")
        second = root / "detail.png"
        cli("export", apartment, second, "--width", "900")
        for settings in (env, responses_env):
            image = json.loads(cli("chat", blank, "build the following plan", "--image", diagram, settings=settings))
            assert image["tools"] == [{"name": "draw_plan", "ok": True}]
            assert len(image["commands"]) >= 7 and not image["applied"]
            pair = json.loads(cli("chat", blank, "build the following plan",
                                  "--image", diagram, "--image", second, settings=settings))
            assert pair["commands"] == image["commands"]
            request = provider.requests[-1]
            message = request["input"][0] if "input" in request else request["messages"][1]
            _, a, b = message["content"]
            assert a["image_url"] != b["image_url"]
        for i, settings in enumerate((env, responses_env)):
            result = json.loads(cli("chat", blank, "use both sheets", "--image", diagram,
                                    "--image", second, "--progress", settings=settings))
            assert not result["incomplete"] and not result["applied"] and result["calls"] == 9
            assert result["commands"][-1]["op"] == "reroute"
            assert result["commands"][-1]["via"] == [[1600, 2000], [1600, 1500]]
            assert [step["name"] for step in result["tools"] if not step["ok"]] == ["draw_measured_plan"]
            for prompt, reason in (("disconnect after sheets", "interrupted"), ("incomplete after sheets", "stopped early")):
                sent = len(provider.requests)
                partial = json.loads(cli("chat", blank, prompt, "--image", diagram, "--image", second, settings=settings))
                assert partial["incomplete"] and not partial["applied"] and partial["calls"] == 7
                assert partial["tools"] == result["tools"][:7] and partial["commands"] == result["commands"][:-1]
                assert reason in partial["text"] and "unfinished reply" not in partial["text"]
                assert len(provider.requests) == sent + 8 and blank.read_bytes() == untouched
            edit_file.write_text(json.dumps(result["commands"]))
            house = root / f"study-{i}.oh3d"
            cli("apply", blank, edit_file, house)
            summary = json.loads(cli("check", house))["levels"][0]
            assert summary["area_m2"] == 12 and summary["outdoor_m2"] == 6.15
            assert summary["rooms"] == 1 and summary["items"] == 4
            drawing = root / f"review-{i}.png"
            cli("export", house, drawing, "--fit", "--services")
            plain = root / f"review-plain-{i}.png"
            cli("export", house, plain, "--fit", "--no-services")
            assert drawing.read_bytes() != plain.read_bytes()
            assert blank.read_bytes() == untouched
        print("Multi-sheet registration, detail overlay, correction, pinned routes, rerouting and review passed.", flush=True)
        assert "annotated" in cli("consult", blank, "describe this image.", "--image", diagram)
        cli("chat", blank, "reject image", "--image", diagram, error="supports images")
        count = len(provider.requests)
        cli("chat", blank, "invalid", "--image", home, error="PNG, JPEG or WebP")
        cli("chat", blank, "invalid", *(["--image", diagram] * 5), error="up to four")
        assert len(provider.requests) == count and blank.read_bytes() == untouched
        print("Both vision formats, metadata removal, image rejection and read-only input passed.", flush=True)

        for i, settings in enumerate((env, responses_env)):
            furniture = json.loads(cli("chat", blank, "build a chest", "--image", diagram, settings=settings))
            assert not furniture["incomplete"] and not furniture["applied"]
            assert all(t["ok"] for t in furniture["tools"]) and furniture["tools"][0]["name"] == "build_furniture"
            command, = furniture["commands"]
            assert command["op"] == "build_furniture" and command["catalogue"]
            swatch = command["design"]["materials"][0]["swatch"]
            assert swatch and all(swatch not in json.dumps(r) for r in provider.requests)
            edit_file.write_text(json.dumps(furniture["commands"]))
            cabinet = root / f"chest-{i}.oh3d"
            cli("apply", blank, edit_file, cabinet)
            assert blank.read_bytes() == untouched
            summary = json.loads(cli("check", cabinet))
            assert summary["levels"][0]["items"] == 1 and summary["assets"] == 2
            revision = json.loads(cli("interpret", cabinet, "open the bottom drawer"))
            assert len(revision) == 1 and revision[0]["id"] == 2
            assert revision[0]["design"]["materials"][0]["swatch"] == swatch
            assert revision[0]["design"]["parts"][-1]["extension"] == 152
            edit_file.write_text(json.dumps(revision))
            opened = root / f"opened-{i}.oh3d"
            cli("apply", cabinet, edit_file, opened)
            assert json.loads(cli("check", opened))["levels"][0]["items"] == 1
            assert json.loads(cli("check", cabinet)) == summary
        print("Custom furniture, texture privacy and saved component revisions passed.", flush=True)

        # A saved provider can be used without a process-wide API key. Even
        # when one exists, it must never be attached to a different base URL.
        with Provider(key=None) as second:
            directory = root / "open-home3d"
            directory.mkdir(exist_ok=True)
            profile = {
                "name": "Test",
                "model": MODEL,
                "base_url": second.base,
                "tools": False,
                "stream": False,
                "instructions": "Use oak when possible.",
            }
            (directory / "providers.json").write_text(json.dumps({"active": 0, "profiles": [profile]}))
            config = {k: v for k, v in env.items() if not k.startswith("OH3D_AI_")}
            config["OPENAI_API_KEY"] = KEY
            assert "perspective" in chat("fresh", settings=config)["text"]
            (req,) = second.requests
            assert not req["stream"] and "tools" not in req
            assert "Use oak" in req["messages"][0]["content"]
            repeated = {**config, "OH3D_AI_BASE_URL": second.base + "/"}
            assert "perspective" in chat("fresh", settings=repeated)["text"]
            assert "tools" not in second.requests[-1] and not second.requests[-1]["stream"]
            assert "Use oak" in second.requests[-1]["messages"][0]["content"]
            assert chat("read", settings=env)["calls"] == 4
            assert "Use oak" not in provider.requests[-1]["messages"][0]["content"]
            chat("move sofa", settings=config, error="disabled")
            assert json.loads(cli("models", settings=config))
            profile.update({"tools": True, "api": "responses"})
            (directory / "providers.json").write_text(json.dumps({"active": 0, "profiles": [profile]}))
            assert chat("rename", settings=config)["commands"] == reply["commands"]
            assert not second.requests[-1]["stream"]
            profile["auth"] = "session"
            (directory / "providers.json").write_text(json.dumps({"active": 0, "profiles": [profile]}))
            chat("fresh", settings=config, error="for this session")
        assert home.read_bytes() == original and not list(root.glob("*.proposal*"))
        assert all(KEY.encode() not in p.read_bytes() for p in root.rglob("*") if p.is_file())
        print("Saved profile, chat-only mode, no auth, no persisted secrets and unmodified input passed.")


if __name__ == "__main__":
    main()
