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
        assert {t["name"] for t in advice["tools"]} == READ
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
            ("loop", "Too many tool calls"),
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
