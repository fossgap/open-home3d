#!/usr/bin/env python3
"""Preview a local design request over stdio. Only --queue creates a proposal."""
import argparse
import itertools
import json
import subprocess
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--live", action="store_true", help="Use a live session socket as the project argument")
    parser.add_argument("request", help="Layout request for the offline placement solver")
    parser.add_argument("--binary", default="open-home3d")
    parser.add_argument("--level-id", type=int, help="Defaults to the first saved floor")
    parser.add_argument("--variant", type=int, choices=range(1, 6), default=1)
    parser.add_argument("--queue", action="store_true", help="Queue the preview for desktop review")
    args = parser.parse_args()
    ids = itertools.count(1)

    with subprocess.Popen([args.binary, "mcp", *(["--live"] if args.live else []), args.project], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as process:
        def send(method, params, notify=False):
            message = {"jsonrpc": "2.0", "method": method, "params": params}
            if not notify:
                message["id"] = next(ids)
            print(json.dumps(message), file=process.stdin, flush=True)
            if notify:
                return
            line = process.stdout.readline()
            if not line:
                raise RuntimeError("The editor closed its MCP connection.")
            reply = json.loads(line)
            if reply.get("id") != message["id"] or "error" in reply:
                raise RuntimeError(reply.get("error", "Unexpected response ID"))
            return reply["result"]

        def tool(name, **arguments):
            result = send("tools/call", {"name": name, "arguments": arguments})
            content = result["content"][0]["text"]
            if result.get("isError"):
                raise RuntimeError(content)
            return json.loads(content)

        info = send("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "local-design-example", "version": "1.0"},
        })
        if info["protocolVersion"] != "2025-11-25" or "tools" not in info["capabilities"]:
            raise RuntimeError("Server does not support the expected protocol and tools.")
        send("notifications/initialized", {}, notify=True)
        project = tool("get_project")
        level = args.level_id if args.level_id is not None else project["levels"][0]["id"]
        idea = tool("suggest_design", level=level, request=args.request, variant=args.variant)
        if idea["revision"] != project["revision"]:
            raise RuntimeError("The project changed. Start a fresh preview.")
        edits = dict(level=level, revision=project["revision"], commands=idea["commands"])
        preview = tool("preview_edits", **edits)
        print(json.dumps({"commands": idea["commands"], "preview": preview}, indent=2))
        if args.queue:
            tool("propose_edits", **edits, message=args.request)
            print(json.dumps(tool("proposal_status"), indent=2))
        process.stdin.close()
        if process.wait(timeout=10):
            raise RuntimeError("Server exited with an error.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError) as exc:
        raise SystemExit(str(exc)) from exc
