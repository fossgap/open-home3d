"""Deterministic OpenAI-compatible test endpoint. Binds only to loopback."""

import contextlib
import json
import os
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

KEY = "test-key-not-a-real-credential"
MODEL = "fixture-chat"
READ = {"get_project", "inspect_objects", "get_estimate", "list_catalog"}
WRITE = {"plan_layout", "describe_edit", "propose_edits"}


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


class Provider:
    def __init__(self, key=KEY):
        self.key = key
        self.requests = []
        self.errors = []
        self.listed = 0
        self.unblock = threading.Event()

    def __enter__(self):
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.provider = self
        self.base = f"http://127.0.0.1:{self.server.server_port}/v1"
        self.thread = threading.Thread(
            target=self.server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True
        )
        self.thread.start()
        return self

    def __exit__(self, kind, value, tb):
        self.unblock.set()
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()
        if kind is None:
            assert not self.errors, self.errors

    def environment(self):
        env = {"OH3D_AI_MODEL": MODEL, "OH3D_AI_BASE_URL": self.base}
        if self.key:
            env["OH3D_AI_API_KEY"] = self.key
        return env

    @contextlib.contextmanager
    def configured(self):
        old = os.environ.copy()
        try:
            clear_provider()
            os.environ.update(self.environment())
            yield self
        finally:
            clear_provider()
            os.environ.update({k: v for k, v in old.items() if k.startswith(("OH3D_AI_", "OPENAI_"))})


def clear_provider():
    for key in list(os.environ):
        if key.startswith(("OH3D_AI_", "OPENAI_")):
            del os.environ[key]


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, code, body, mime="application/json"):
        self.send_response(code)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def authorized(self):
        expected = self.server.provider.key
        auth = self.headers.get("Authorization")
        if auth != ("Bearer " + expected if expected else None):
            self.respond(401, b'{"error":{"message":"private response text"}}')
            return False
        return True

    def do_GET(self):
        if not self.authorized():
            return
        if self.path != "/v1/models":
            self.respond(404, b"")
            return
        self.server.provider.listed += 1
        self.respond(
            200,
            encode({"data": [{"id": name} for name in ["other-model", MODEL, MODEL, "", "invalid\nname"]]}),
        )

    def do_POST(self):
        if not self.authorized():
            return
        provider = self.server.provider
        try:
            assert self.path in ("/v1/chat/completions", "/v1/responses"), self.path
            body = self.rfile.read(int(self.headers["Content-Length"]))
            assert KEY.encode() not in body
            assert not any(
                term in body for term in (b".oh3d", b"asset-secret", b"photo-secret", b"provider-file-secret")
            )
            data = json.loads(body)
            assert data["model"] in (MODEL, "other-model")
            assert isinstance(data["stream"], bool)
            provider.requests.append(data)
            if self.path == "/v1/responses":
                self.response_turn(data)
            else:
                self.turn(data)
        except (BrokenPipeError, ConnectionResetError):
            pass  # The Stop button must close the transport.
        except (AssertionError, KeyError, TypeError, ValueError, IndexError, StopIteration) as error:
            provider.errors.append(repr(error))
            self.respond(500, b"{}")

    def response_turn(self, data):
        assert data["store"] is False
        assert data["instructions"] and "messages" not in data and "previous_response_id" not in data
        assert {tool["name"] for tool in data["tools"]} == READ | WRITE
        assert all(tool["type"] == "function" and not tool["strict"] for tool in data["tools"])
        messages = data["input"]
        assert messages[0]["role"] == "user"
        prompt = messages[0]["content"]
        content = ""
        if len(messages) == 1:
            items = [
                {"type": "reasoning", "encrypted_content": "opaque", "summary": []},
                {
                    "type": "function_call",
                    "id": "fc_123",
                    "call_id": "c_123",
                    "name": "propose_edits",
                    "arguments": json.dumps(
                        {"commands": [{"op": "rename", "id": 20, "name": "Reading room"}]}
                    ),
                },
            ]
        else:
            assert messages[1]["encrypted_content"] == "opaque" and messages[2]["id"] == "fc_123"
            output = messages[3]
            assert output["type"] == "function_call_output" and output["call_id"] == "c_123"
            assert json.loads(output["output"])["applied"] is False
            content = "The reading room is ready to preview."
            items = [
                {
                    "type": "message",
                    "role": "assistant",
                    "content": [{"type": "output_text", "text": content}],
                }
            ]
        response = {
            "object": "response",
            "status": "completed",
            "usage": {"total_tokens": 12},
            "output": items,
        }
        if data["stream"]:
            events = [
                {"type": "response.created"},
                {"type": "response.reasoning_summary_text.delta", "delta": "hidden reasoning"},
            ]
            if content:
                events += [
                    {"type": "response.output_text.delta", "delta": content[:4]},
                    {"type": "response.output_text.delta", "delta": content[4:]},
                ]
            if prompt != "incomplete":
                events.append({"type": "response.completed", "response": response})
            self.respond(
                200,
                b"".join(
                    b"event: " + event["type"].encode() + b"\ndata: " + encode(event) + b"\n\n"
                    for event in events
                ),
                "text/event-stream",
            )
        else:
            self.respond(200, encode(response))

    def turn(self, data):
        messages = data["messages"]
        assert messages[0]["role"] == "system"
        question = max(i for i, msg in enumerate(messages) if msg["role"] == "user")
        prompt = messages[question]["content"].strip().lower()
        answers = messages[question + 1 :]
        names = {t["function"]["name"] for t in data.get("tools", [])}
        assert names in (READ | WRITE, READ, set())
        if not names:
            assert "tools" not in data and "Active level ID" not in messages[0]["content"]
            assert "Selected IDs" not in messages[0]["content"]
        for t in data.get("tools", []):
            assert t["type"] == "function" and t["function"]["parameters"]["type"] == "object"
        results, outstanding = [], []
        for message in answers:
            if message["role"] == "assistant":
                assert not outstanding
                outstanding = [c["id"] for c in message["tool_calls"]]
            else:
                assert message["role"] == "tool" and message["tool_call_id"] == outstanding.pop(0)
                results.append(json.loads(message["content"]))
        assert not outstanding
        self.round = len(results)
        self.stream = data["stream"] and prompt != "plain json"
        provider = self.server.provider
        if prompt == "slow":
            provider.unblock.wait(20)
            return self.reply("Stopped reply must be ignored")
        if prompt == "redirect":
            self.send_response(307)
            self.send_header("Location", provider.base + "/secret")
            self.end_headers()
            return
        if prompt == "unavailable":
            return self.respond(503, b'{"error":"private response text"}')
        if prompt == "limit":
            return self.respond(429, b'{"error":"private response text"}')
        if prompt == "invalid":
            return self.respond(200, b'{"malformed":true}')
        if prompt == "truncated":
            return self.respond(
                200, b'data: {"choices":[{"delta":{"content":"partial"}}]}\n\n', "text/event-stream"
            )
        if prompt == "filtered":
            return self.respond(
                200,
                encode({"choices": [{"message": {"content": "partial"}, "finish_reason": "content_filter"}]}),
            )
        if prompt == "too large":
            return self.respond(200, encode({"choices": [{"message": {"content": "x" * 65537}}]}))
        if prompt == "loop":
            return self.calls(("get_project", {}))
        if prompt == "forbidden":
            if not results:
                return self.calls(("approve", {}), ("read_file", {"path": "/tmp/foo"}), ("run_plugin", {}))
            assert all("error" in result and result["applied"] is False for result in results)
            return self.reply("These operations are unavailable.")
        if prompt == "raw text":
            return self.reply('[{"op":"delete","id":23}]')
        if prompt in ("read", "advice", "which room has the most space?"):
            if not results:
                return self.calls(
                    ("get_project", {}),
                    ("get_estimate", {"limit": 1}),
                    ("inspect_objects", {"ids": [23]}),
                    ("list_catalog", {"query": "palm"}),
                )
            assert results[0]["room_count"] == 3 and results[1]["currency"] == "EUR"
            assert results[2]["entries"][0]["id"] == 23 and results[3]["entries"][0]["kind"] == "plant"
            return self.reply("**Living & dining** is the largest room.\n\nIts area is 27.05 m².")
        if prompt in ("layout", "suggest a new living room layout", "kitchen", "add a plant to the bedroom"):
            if not results:
                return self.calls(("get_project", {}))
            if len(results) == 1:
                if prompt == "kitchen":
                    plan = {"task": "kitchen", "direction": "north", "island": True}
                elif prompt.startswith("add"):
                    plan = {"task": "place", "kind": "plant"}
                else:
                    plan = {"task": "furnish", "purpose": "living"}
                target = "Bedroom" if prompt.startswith("add") else "Living"
                plan["room"] = next(r["id"] for r in results[0]["rooms"] if target in r["name"])
                return self.calls(("plan_layout", plan))
            assert results[-1]["status"] == "preview_only"
            return self.reply("The layout is ready for review.")
        if prompt == "bad edit":
            if not results:
                return self.calls(("propose_edits", {"commands": [{"op": "delete", "id": 999999}]}))
            assert "error" in results[-1]
            return self.reply("An edit failed.")
        if prompt == "repair":
            if not results:
                return self.calls(("propose_edits", {"commands": [{"op": "delete", "id": 999999}]}))
            assert "error" in results[0]
            if len(results) == 1:
                return self.calls(
                    ("propose_edits", {"commands": [{"op": "rename", "id": 20, "name": "Studio"}]})
                )
            return self.reply("I corrected the object reference.")
        if prompt in ("paint it", "keep that move and make it teal."):
            assert question >= 3 and "pending review" in messages[question - 1]["content"].lower()
            if not results:
                return self.calls(("inspect_objects", {"ids": [23]}))
            if len(results) == 1:
                assert results[0]["entries"][0]["center"] == [755, results[0]["entries"][0]["center"][1]]
                return self.calls(
                    ("propose_edits", {"commands": [{"op": "paint", "id": 23, "color": [60, 110, 120]}]})
                )
            assert results[-1]["edits"] == 2 and not results[-1]["applied"]
            return self.reply("I added the teal finish to your preview.")
        if prompt in (
            "move sofa",
            "multi",
            "partial",
            "replace",
            "read only edit",
            "move\nsofa",
            "move the sofa 10 cm east.",
        ):
            if not results:
                return self.calls(("get_project", {}), ("describe_edit", {"op": "move"}))
            if prompt == "read only edit":
                if len(results) == 2:
                    return self.calls(("propose_edits", {"commands": [{"op": "delete", "id": 23}]}))
                assert results[-1].get("error") and not results[-1]["applied"]
                return self.reply("Read-only tools prevented the edit.")
            if len(results) == 2:
                assert results[1]["properties"]["op"]["const"] == "move"
                return self.calls(
                    ("propose_edits", {"commands": [{"op": "move", "id": 23, "delta": [100, 0]}]})
                )
            if len(results) == 3 and prompt in ("multi", "partial", "replace"):
                return self.calls(
                    (
                        "propose_edits",
                        {
                            "replace": prompt == "replace",
                            "commands": [
                                {
                                    "op": "rename",
                                    "id": 999999 if prompt == "partial" else 23,
                                    "name": "Reading sofa",
                                }
                            ],
                        },
                    )
                )
            return self.reply("The sofa would move **10 cm east**. Review the change in both views.")
        if prompt == "check outcome":
            assert question >= 3 and "user approved" in messages[question - 1]["content"].lower()
            return self.reply("You approved the last preview.")
        if prompt == "fresh":
            assert question == 1
        return self.reply("A fresh perspective on your space.")

    def reply(self, text):
        self.output({"role": "assistant", "content": text}, "stop")

    def calls(self, *requests):
        calls = [
            {
                "id": f"call_{self.round}_{i}",
                "type": "function",
                "function": {"name": name, "arguments": json.dumps(args)},
            }
            for i, (name, args) in enumerate(requests)
        ]
        self.output({"role": "assistant", "content": None, "tool_calls": calls}, "tool_calls")

    def output(self, message, reason):
        if not self.stream:
            self.respond(
                200,
                encode(
                    {
                        "choices": [{"message": message, "finish_reason": reason}],
                        "usage": {"total_tokens": 37},
                    }
                ),
            )
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.end_headers()

        def event(delta, finish=None):
            data = encode({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
            self.wfile.write(b"data: " + data + b"\r\n\r\n")
            self.wfile.flush()

        self.wfile.write(b": ping\r\n\r\n")
        event({"role": "assistant"})
        if "tool_calls" in message:
            for n in (0, 1):
                for i, call in enumerate(message["tool_calls"]):
                    fn = call["function"]
                    delta = (
                        {
                            "id": call["id"],
                            "type": "function",
                            "function": {"name": fn["name"], "arguments": fn["arguments"][:1]},
                        }
                        if n == 0
                        else {"function": {"arguments": fn["arguments"][1:]}}
                    )
                    event({"tool_calls": [{"index": i, **delta}]})
        else:
            for piece in (message["content"][:5], message["content"][5:]):
                event({"content": piece})
                time.sleep(0.005)
        event({}, reason)
        self.wfile.write(b'data: {"choices":[],"usage":{"total_tokens":37}}\n\ndata: [DONE]\n\n')
        self.wfile.flush()
