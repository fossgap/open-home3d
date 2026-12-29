"""Deterministic OpenAI-compatible test endpoint. Binds only to loopback."""

import base64
import contextlib
import json
import os
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

KEY = "test-key-not-a-real-credential"
MODEL = "fixture-chat"
READ = {"get_project", "inspect_objects", "get_estimate", "list_catalog", "inspect_furniture", "review_drawing"}
WRITE = {
    "apply_finishes", "fit_vanity",
    "draw_plan", "draw_measured_plan", "adjust_openings", "draw_outdoor", "install_fixtures", "draw_connections",
    "correct_drawing", "create_apartment", "plan_layout", "describe_edit", "propose_edits", "build_furniture",
}


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


PLAN = {
    "rooms": [
        {"name": "Living room", "a": [0, 0], "b": [4120, 3120]},
        {"name": "Bedroom", "a": [4120, 0], "b": [7240, 3120]},
    ],
    "openings": [
        {"kind": "door", "at": [4120, 1560], "width": 830, "toward": [5000, 1560], "hinge": [4120, 1145]},
        {"kind": "window", "at": [5800, 0], "width": 1200},
        {"kind": "door", "at": [800, 3120], "width": 930, "toward": [800, 2000], "hinge": [1265, 3120]},
    ],
}


def reference_step(results):
    """Check a multi-sheet draft, including a rejected edit and a correction."""
    frame = {"image": 2, "origin": [20, 20], "mm_per_pixel": 10}
    step = len(results)
    if step == 0:
        return "inspect_sheet", {"image": 2, "mode": "colors"}
    if step == 1:
        assert results[0]["pixels"][0] > 420
        return "draw_measured_plan", {
            "frame": {"image": 1, "origin": [10, 10], "mm_per_pixel": 20},
            "walls": [{"points": [[10, 10], [215, 10], [215, 165], [10, 165], [10, 10]], "thickness": 100}],
            "rooms": [{"name": "Study", "at": [0, 0], "area_m2": 12}],
            "openings": [{"at": [110, 165], "kind": "door", "width": 900, "toward": [100, 100],
                          "settings": {"glazed": True, "shutter": "remote"}}],
            "spans": [{"axis": "x", "at": [75, 120], "mm": 4000}],
            "show_dimensions": True,
        }
    if step == 2:
        assert not results[-1]["applied"] and "not enclosed" in results[-1]["error"]
        return "correct_drawing", {"changes": [{"path": "/rooms/0/at", "value": [90, 90]}]}
    if step == 3:
        assert not results[-1]["applied"] and not results[-1]["survey"]["check_dimensions"]
        return "inspect_sheet", {"image": 2, "mode": "detail", "region": [10, 10, 160, 110],
                                 "frame": frame, "overlay": "architecture"}
    if step == 4:
        assert results[-1]["view_pixels"] == [750, 500]
        return "draw_outdoor", {
            "name": "Patio", "points": [[0, 3150], [4100, 3150], [4100, 4650], [0, 4650]],
            "area_m2": 6.15, "rails": [2], "align_edge": 0, "tile_mm": [300, 300],
        }
    if step == 5:
        assert not results[-1]["applied"] and results[-1]["survey"]["outdoor_m2"] == 6.15
        return "install_fixtures", {
            "frame": frame, "room": "Study",
            "items": [{"kind": "dcl", "at": [220, 170]},
                      {"kind": "switch", "at": [25, 220], "center_height": 1100, "wall": "west"},
                      {"kind": "wall-light-point", "at": [305, 25], "wall": "north"}],
        }
    if step == 6:
        light, switch, wall = results[-1]["survey"]["installed"]
        assert switch["center_height"] == 1100 and wall["center_height"] == 1800
        checks = results[-1]["checks"]
        assert checks["indoor_m2"] == 12 and checks["outdoor_m2"] == 6.15
        assert checks["light_points_without_pinned_route"] == [light["id"], wall["id"]]
        assert "ceiling_mounts_to_check_id_gap_mm" not in checks
        return "draw_connections", {
            "frame": frame,
            "keynotes": [{"at": [75, 56], "code": "L", "text": "Wall light"}],
            "routes": [{"name": "Study light", "from": switch["id"], "to": light["id"],
                        "via": [[220, 220]], "system": "lighting"}],
        }
    if step == 7:
        assert not results[-1]["applied"]
        assert len(results[-1]["checks"]["light_points_without_pinned_route"]) == 1
        return "review_drawing", {}
    if step == 9:
        assert not results[-1]["applied"]
        assert len(results[-1]["checks"]["light_points_without_pinned_route"]) == 1
        return None
    assert step == 8
    review = results[-1]
    assert review["indoor_m2"] == 12 and review["outdoor_m2"] == 6.15
    assert review["no_opening_path_from_largest_room"] == []
    assert len(review["light_points_without_pinned_route"]) == 1
    route, = review["routes_id_system_from_to_bends"]
    return "draw_connections", {
        "frame": frame, "reroute": [{"id": route[0], "via": [[180, 220], [180, 170]]}],
    }


def chest(photo):
    wood = {"name": "Oak", "finish": "oak"}
    if photo:
        wood["sample"] = [0.46, 0.34, 0.66, 0.43]
    return {
        "name": "Oak chest",
        "materials": [wood, {"name": "Iron", "color": [29, 29, 32], "finish": "metal"}],
        "parts": [
            {"name": "Stand", "material": "Iron", "shape": "frame", "size": [300, 300, 800],
             "thickness": 16, "rail_height": 74, "radius": 1},
            {"name": "Sides", "material": "Oak", "shape": "box", "at": [16, 0, 90],
             "size": [12, 300, 694], "count": 2, "step": [256, 0, 0], "vertical_grain": True},
            {"name": "Top", "material": "Oak", "shape": "box", "at": [16, 16, 784], "size": [268, 268, 16]},
            {"name": "Back", "material": "Oak", "shape": "box", "at": [28, 12, 90], "size": [244, 4, 694]},
            {"name": "Base", "material": "Oak", "shape": "box", "at": [28, 16, 90], "size": [244, 268, 12]},
            *[{"name": f"Drawer {i + 1}", "material": "Oak", "shape": "drawer", "at": [29, 18, 614 - i * 170],
               "size": [242, 280, 167], "thickness": 12, "notch": [86, 28]} for i in range(4)],
        ],
    }


def check_drawing(result):
    assert result["floor"]["openings"] == 3 and not result["applied"]
    openings = {tuple(o["at"]): o for o in result["floor"]["opening_positions_mm"]}
    assert openings[5800, 0]["kind"] == "window" and "hinge" not in openings[5800, 0]
    inner, entry = openings[4120, 1560], openings[800, 3120]
    assert inner["hinge"][1] < 1560 and inner["toward"][0] > 4120
    assert entry["hinge"][0] > 800 and entry["toward"][1] < 3120


def user_text(message, responses=False):
    content = message["content"]
    if isinstance(content, str):
        return content
    text, *images = content
    assert 1 <= len(images) <= 4
    for image in images:
        if responses:
            assert text["type"] == "input_text" and image["type"] == "input_image"
            assert image["detail"] == "high"
            url = image["image_url"]
        else:
            assert text["type"] == "text" and image["type"] == "image_url"
            url = image["image_url"]["url"]
        header, data = url.split(",", 1)
        raw = base64.b64decode(data, validate=True)
        assert (header == "data:image/png;base64" and raw.startswith(b"\x89PNG")) or (
            header == "data:image/jpeg;base64" and raw.startswith(b"\xff\xd8")
        )
        assert b"private-metadata" not in raw
    return text["text"]


SOURCE = "https://design.example/sofa?variant=oak"
LOOKUP = "Example sofa wall clearance"
PRODUCT_PDF = "https://fixtures.example/technical.pdf"
BROKEN_PDF = "https://fixtures.example/incomplete.pdf"
FINISH_SHEETS = {
    "Plank data": ("https://design.example/planks", "Light oak, 18 × 110 cm, 5 mm thick."),
    "Vanity data": ("https://design.example/vanity", "Single basin, two drawers, 600 mm wide."),
}


def check_research(result):
    assert "100 mm" in result["summary"]
    assert result["sources"] == [{"id": 1, "url": SOURCE, "title": "Furniture guide"}]


class Provider:
    handler_class = None

    def __init__(self, key=KEY):
        self.key = key
        self.requests = []
        self.errors = []
        self.listed = 0
        self.unblock = threading.Event()

    def __enter__(self):
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), self.handler_class or Handler)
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

    def drop_stream(self, *, incomplete=False):
        # A provider stream can end with ordinary EOF or with a broken body
        # while it is still proposing work. Neither is an accepted reply.
        if self.path == "/v1/responses":
            event = {"type": "response.output_text.delta", "delta": "unfinished reply"}
        else:
            tool = {"name": "propose_edits", "arguments": '{"commands":[{"op":"rename","id":20,"name":"Unfinished"}]}'}
            event = {"choices": [{"delta": {"content": "unfinished reply", "tool_calls": [
                {"id": "unfinished", "type": "function", "index": 0, "function": tool}]}}]}
        chunk = b"data: " + encode(event) + b"\n\n"
        if incomplete:
            return self.respond(200, chunk, "text/event-stream")
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(chunk) + 32))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(chunk)
        self.close_connection = True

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
                term in body for term in (b".oh3d", b"asset-secret", b"photo-secret", b"provider-file-secret", b"private-diagram")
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

    def search(self, data):
        # The isolated search must not receive the full prompt, image, history,
        # editor tools, user preferences or the user's home location.
        assert data["stream"] is False
        assert "Use oak" not in str(data) and "Active level ID" not in str(data)
        assert "data:image/" not in str(data) and "Furniture guide" not in str(data)
        citation = {"url": SOURCE + "&utm_source=provider", "title": "Furniture guide"}
        text = "The test sofa has 100 mm clearance. [unverified](https://unsourced.example/)"
        if self.path == "/v1/responses":
            query = data["input"]
            assert query in {LOOKUP, "washstand drawing", "unreadable drawing"} and data["store"] is False
            if query != LOOKUP:
                pdf = PRODUCT_PDF if query == "washstand drawing" else BROKEN_PDF
                citation = {"url": pdf + "#page=2", "title": "Dimensioned washstand"}
                text = "One basin on two overlay drawers. See the side elevation."
            assert data["tools"] == [{"type": "web_search", "external_web_access": True}]
            assert data["include"] == ["web_search_call.action.sources"]
            assert data["tool_choice"] == "required" and data["max_tool_calls"] <= 4
            output = [
                {"type": "web_search_call", "status": "completed", "action": {
                    "type": "search", "sources": [{"url": SOURCE}, {"url": "https://127.0.0.1/"}]}},
                {"type": "message", "role": "assistant", "content": [
                    {"type": "output_text", "text": text, "annotations": [{"type": "url_citation", **citation}]}]},
            ]
            return self.respond(200, encode({"status": "completed", "output": output, "usage": {"total_tokens": 19}}))
        assert set(data) == {"model", "stream", "messages", "web_search_options"}
        assert data["web_search_options"] == {}
        system, user = data["messages"]
        assert system["role"] == "system" and user["role"] == "user"
        query = user["content"]
        if query == "Rejected":
            return self.respond(400, b'{"error":"private response text"}')
        if query == "Wait":
            self.server.provider.unblock.wait(20)
        if query in FINISH_SHEETS:
            url, text = FINISH_SHEETS[query]
            citation = {"url": url, "title": query}
        else:
            assert query in (LOOKUP, LOOKUP.lower(), "Wait", "Uncited")
        annotation = {"type": "url_citation", "url_citation": citation}
        message = {"role": "assistant", "content": text, "annotations": [] if query == "Uncited" else [annotation]}
        self.respond(200, encode({"choices": [{"message": message, "finish_reason": "stop"}],
                                  "usage": {"total_tokens": 19}}))

    def document(self, data):
        assert set(data) == {"model", "stream", "instructions", "store", "input"}
        assert data["store"] is False and data["stream"] is False
        assert data["input"][0]["role"] == "user" and len(data["input"]) == 1
        doc, query = data["input"][0]["content"]
        assert doc["type"] == "input_file" and doc["file_url"] in (PRODUCT_PDF, BROKEN_PDF)
        assert query["type"] == "input_text" and "measure" in data["instructions"]
        for private in ("data:image/", "Active level ID", "Use oak", "private case", "Dimensioned washstand"):
            assert private not in str(data)
        result = [{"type": "message", "role": "assistant", "content": [
            {"type": "output_text", "text": "Bowl 455 × 285, feet 35, fronts 296 mm.",
             "annotations": [{"type": "url_citation", "url": "https://unrelated.example/"}]}]}]
        return self.respond(200, encode({"status": "completed" if doc["file_url"] == PRODUCT_PDF else "incomplete",
                                         "output": result, "usage": {"total_tokens": 23}}))

    def response_turn(self, data):
        if isinstance(data.get("input"), str):
            return self.search(data)
        if "tools" not in data and isinstance(data["input"][0]["content"], list):
            return self.document(data)
        assert data["store"] is False
        assert data["instructions"] and "messages" not in data and "previous_response_id" not in data
        vision = isinstance(data["input"][0]["content"], list)
        names = {tool["name"] for tool in data["tools"]}
        assert ("web_search" in names) == ("read_product_sheet" in names) == ("inspect_product_image" in names)
        assert names - {"web_search", "read_product_sheet", "inspect_product_image"} == READ | WRITE | ({"trace_plan", "sample_material", "inspect_sheet"} if vision else set())
        assert all(tool["type"] == "function" and not tool["strict"] for tool in data["tools"])
        messages = data["input"]
        assert messages[0]["role"] == "user"
        prompt = user_text(messages[0], responses=True)
        furniture = prompt == "build a chest"
        content = ""
        if prompt in {"private case", "sheet unavailable", "sheet disabled"}:
            def action(name, args):
                return [{"type": "function_call", "call_id": "id_" + str(len(results)),
                         "name": name, "arguments": json.dumps(args)}]
            results = [json.loads(m["output"]) for m in messages if m.get("type") == "function_call_output"]
            assert ("read_product_sheet" in names) == (prompt != "sheet disabled")
            if prompt == "sheet disabled":
                if not results:
                    items = action("read_product_sheet", {"source_id": 1})
                else:
                    assert "disabled" in results[-1]["error"]
                    content = "Search is off."
            elif not results:
                items = action("web_search", {"query": "washstand drawing" if prompt == "private case" else "unreadable drawing"})
            elif len(results) == 1:
                assert results[0]["sources"][0]["id"] == 1
                items = action("read_product_sheet", {"source_id": 1})
            elif prompt == "sheet unavailable":
                assert "could not read" in results[-1]["error"]
                content = "No drawing available."
            elif len(results) == 2:
                assert results[1]["source_id"] == 1 and "455 × 285" in results[1]["summary"]
                items = action("read_product_sheet", {"source_id": 1})
            elif len(results) == 3:
                assert results[1] == results[2]
                items = action("read_product_sheet", {"source_id": 1, "url": "https://unrelated.example/doc.pdf"})
            elif len(results) == 4:
                assert "public PDF" in results[-1]["error"]
                items = action("fit_vanity", {"id": 48, "product": "Ash vanity", "source_id": 1,
                                             "color": [117, 107, 99], "finish": "oak",
                                             "cabinet_mm": [600, 450, 600], "top_mm": [610, 460, 20],
                                             "bowl_mm": [455, 285], "foot_width_mm": 35, "feet_mm": 220,
                                             "drawer_front_mm": 296, "drawer_rows": 2, "basins": 1})
            else:
                details = results[-1]["products"]["checked"][0]
                assert details["bowl_mm"] == [455, 285] and details["drawer_front_mm"] == 296
                content = "The vanity is ready [1]."
            if content:
                items = [{"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": content}]}]
        elif prompt == "look up sofa clearance":
            assert "web_search" in names
            if len(messages) == 1:
                items = [{"type": "function_call", "call_id": "lookup", "name": "web_search",
                          "arguments": json.dumps({"query": LOOKUP})}]
            else:
                assert messages[-1]["type"] == "function_call_output" and messages[-1]["call_id"] == "lookup"
                check_research(json.loads(messages[-1]["output"]))
                content = "The recommended clearance is 100 mm [1]."
                items = [{"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": content}]}]
        elif prompt in ("use both sheets", "disconnect after sheets", "incomplete after sheets"):
            assert len(messages[0]["content"]) == 3
            results = [json.loads(m["output"]) for m in messages if m.get("type") == "function_call_output"]
            views = [m for m in messages[1:] if m.get("role") == "user"]
            assert len(views) == int(len(results) >= 4)
            if views:
                assert user_text(views[0], responses=True).startswith("Editor detail 1 from attachment 2")
            if len(results) == 7 and prompt != "use both sheets":
                return self.drop_stream(incomplete=prompt == "incomplete after sheets")
            action = reference_step(results)
            if action:
                name, arguments = action
                items = [{"type": "function_call", "call_id": f"tool_{len(results)}", "name": name,
                          "arguments": json.dumps(arguments)}]
            else:
                content = "Study, patio and lighting are ready."
                items = [{"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": content}]}]
        elif len(messages) == 1:
            items = [
                {"type": "reasoning", "encrypted_content": "opaque", "summary": []},
                {
                    "type": "function_call",
                    "id": "fc_123",
                    "call_id": "c_123",
                    "name": "build_furniture" if furniture else "draw_plan" if vision else "propose_edits",
                    "arguments": json.dumps(
                        chest(vision) if furniture else PLAN if vision else {"commands": [{"op": "rename", "id": 20, "name": "Reading room"}]}
                    ),
                },
            ]
        else:
            assert messages[1]["encrypted_content"] == "opaque" and messages[2]["id"] == "fc_123"
            output = messages[3]
            assert output["type"] == "function_call_output" and output["call_id"] == "c_123"
            assert json.loads(output["output"])["applied"] is False
            if furniture:
                assert json.loads(output["output"])["furniture"]["size_mm"] == [300, 300, 800]
            elif vision:
                check_drawing(json.loads(output["output"]))
            content = "The chest is ready." if furniture else "The plan is ready." if vision else "The reading room is ready to preview."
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
        if "web_search_options" in data:
            return self.search(data)
        messages = data["messages"]
        views = [m for m in messages if m["role"] == "user" and isinstance(m["content"], list)
                 and user_text(m).startswith("Editor detail ")]
        messages = [m for m in messages if m not in views]
        assert messages[0]["role"] == "system"
        question = max(i for i, msg in enumerate(messages) if msg["role"] == "user")
        images = [m for m in messages if m["role"] == "user" and isinstance(m["content"], list)]
        assert len(images) <= 1
        prompt = user_text(messages[question]).strip().lower()
        answers = messages[question + 1 :]
        names = {t["function"]["name"] for t in data.get("tools", [])}
        reads = READ | ({"sample_material", "inspect_sheet"} if images else set())
        assert ("web_search" in names) == ("inspect_product_image" in names)
        assert names - {"web_search", "inspect_product_image"} in (reads | WRITE | ({"trace_plan"} if images else set()), reads, set())
        if not names - {"web_search", "inspect_product_image"}:
            assert "Active level ID" not in messages[0]["content"]
            assert "web_search" in names or "tools" not in data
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
        if prompt == "what was the source":
            assert "web_search" not in names and SOURCE in messages[question - 1]["content"]
            assert "unsourced.example" not in str(messages)
            return self.reply("The Furniture guide.")
        if prompt == "try disabled":
            assert "web_search" not in names
            if not results:
                return self.calls(("web_search", {"query": LOOKUP}))
            assert "disabled" in results[0]["error"]
            return self.reply("Search is off.")
        if prompt == "finish from attachment":
            assert images and "sample_material" in names and "inspect_product_image" not in names
            if not results:
                return self.calls(("sample_material", {"image": 1, "sample": [0.2, 0.25, 0.52, 0.65]}))
            measurement = results[0]
            assert measurement["sample_id"] == 1 and len(measurement["average_rgb"]) == 3
            assert not any('"swatch":' in json.dumps(r) or "base64" in str(r) for r in results)
            if len(results) == 1:
                return self.calls(("apply_finishes", {"finishes": [
                    {"target": "floor", "ids": [20, 21], "finish": "oak", "size_mm": [180, 1100],
                     "product": "Photo boards", "sample_id": 1, "color": [255, 0, 0]},
                    {"target": "walls", "room": 21, "ids": [10], "finish": "tile", "size_mm": [600, 300],
                     "product": "Photo wall", "sample_id": 1, "decor": True}
                ]}))
            if len(results) == 2:
                proof = results[1]["products"]["checked"][0]["material"]
                assert proof["sampled"] and proof["color"] == measurement["average_rgb"]
                return self.calls(("fit_vanity", {
                    "id": 48, "product": "Photo vanity", "sample_id": 1,
                    "finish": "oak", "cabinet_mm": [600, 450, 600], "top_mm": [610, 460, 20],
                    "feet_mm": 220, "drawer_rows": 2, "basins": 1,
                }))
            assert results[2]["products"]["checked"][0]["cabinet_rgb"] == measurement["average_rgb"]
            return self.reply("Applied the sample to the preview.")
        if prompt == "blocked visual":
            if not results:
                return self.calls(("inspect_product_image", {"source_id": 1, "url": "http://127.0.0.1/"}))
            assert "error" in results[0]
            return self.reply("Image unavailable.")
        if prompt == "research and fit products":
            assert {"apply_finishes", "fit_vanity", "web_search"} <= names
            if not results:
                return self.calls(*[("web_search", {"query": key}) for key in FINISH_SHEETS])
            if len(results) == 2:
                for index, result in enumerate(results, 1):
                    assert result["sources"][0]["id"] == index
                return self.calls(("inspect_objects", {"ids": [20, 21, 48]}))
            if len(results) == 3:
                assert {r["id"] for r in results[2]["entries"]} == {20, 21, 48}
                tile = {"target": "walls", "room": 21, "finish": "tile", "size_mm": [600, 300],
                        "color": [175, 175, 175], "provisional": True}
                return self.calls(("apply_finishes", {"finishes": [
                    {"target": "floor", "ids": [20, 21], "product": "Light oak", "finish": "oak",
                     "color": [164, 145, 132], "size_mm": [180, 1100], "thickness_mm": 5, "source_id": 1},
                    {**tile, "product": "Grey"},
                    {**tile, "ids": [10], "decor": True, "product": "Grey relief"},
                ]}))
            if len(results) == 4:
                assert results[3]["products"]["total"] == 6 and not results[3]["applied"]
                return self.calls(("fit_vanity", {
                    "id": 48, "product": "Ash vanity", "source_id": 2, "color": [117, 107, 99],
                    "finish": "oak", "cabinet_mm": [600, 450, 600], "top_mm": [610, 460, 20],
                    "feet_mm": 220, "drawer_rows": 2, "basins": 1,
                }))
            if len(results) == 5:
                assert results[4]["products"]["checked"][0]["top_height_mm"] == 840
                return self.calls(("inspect_objects", {"ids": [20, 21, 48]}))
            entries = {item["id"]: item for item in results[-1]["entries"]}
            assert entries[20]["floor"]["piece_mm"] == [1100, 180]
            assert entries[48]["assembled"] and entries[48]["surface"]["has_source"]
            assert len(entries[21]["wall_finishes"]) == 4
            assert "design.example" not in json.dumps(results[3:])
            return self.reply("Floor [1] and vanity [2] ready. Tile layout is provisional.")
        if prompt in ("look up sofa clearance", "research and move sofa", "repeat lookup", "uncited", "rejected",
                      "wait", "no editor", "bad query", "query limit"):
            assert "web_search" in names
            if prompt == "no editor":
                assert names == {"web_search", "inspect_product_image"}
                if not results:
                    return self.calls(("get_project", {}), ("web_search", {"query": LOOKUP}))
                assert "disabled" in results[0]["error"] and "level" not in results[0]
                check_research(results[1])
            elif prompt in ("uncited", "rejected", "bad query", "query limit"):
                if not results:
                    if prompt == "query limit":
                        return self.calls(*[("web_search", {"query": text}) for text in
                                            (LOOKUP, "Uncited", "Rejected", LOOKUP.lower(), "Excess")])
                    args = {"query": "x"*401} if prompt == "bad query" else {"query": prompt.title()}
                    return self.calls(("web_search", args))
                assert "error" in results[-1] and "summary" not in results[-1]
                if prompt == "query limit":
                    assert "limit" in results[-1]["error"]
                return self.reply(results[-1]["error"])
            elif not results:
                search = ("web_search", {"query": "Wait" if prompt == "wait" else LOOKUP})
                return self.calls(search, search) if prompt == "repeat lookup" else self.calls(search)
            else:
                check_research(results[0])
                if prompt == "repeat lookup":
                    assert results[1] == results[0]
                if prompt == "research and move sofa":
                    if len(results) == 1:
                        return self.calls(("inspect_objects", {"query": "sofa"}))
                    if len(results) == 2:
                        sofa, = results[1]["entries"]
                        command = {"op": "move", "id": sofa["id"], "delta": [100, 0]}
                        return self.calls(("propose_edits", {"commands": [command]}))
                    assert results[2]["edits"] == 1 and not results[2]["applied"]
            return self.reply("The guide recommends **100 mm** of clearance [1].")
        if prompt in ("use both sheets", "disconnect after sheets", "incomplete after sheets"):
            assert len(images) == 1 and len(images[0]["content"]) == 3
            assert len(views) == int(len(results) >= 4)
            if views:
                assert user_text(views[0]).startswith("Editor detail 1 from attachment 2")
            if len(results) == 7 and prompt != "use both sheets":
                return self.drop_stream(incomplete=prompt == "incomplete after sheets")
            action = reference_step(results)
            if action:
                return self.calls(action)
            return self.reply("Study, patio and lighting are ready.")
        assert not views
        if prompt == "reject image":
            assert images
            return self.respond(400, b'{"error":"private response text"}')
        if prompt == "describe this image.":
            assert images and names in (reads, set())
            return self.reply("An annotated floor plan.")
        if prompt in ("build this floor plan.", "build the floor plan or furniture shown in this image.", "build the following plan", "use 7.24 metres"):
            assert len(images) == 1
            if prompt == "use 7.24 metres":
                assert images[0] == messages[question - 2]
            if not results:
                return self.calls(("draw_plan", PLAN))
            check_drawing(results[0])
            return self.reply("Two rooms and three openings are ready to review.")
        if prompt == "build two pieces":
            if not results:
                # The two pieces exercise text-only construction, indexed
                # geometry, tapered parts and separate library decisions.
                return self.calls(
                    ("build_furniture", {
                        "name": "Wedge", "materials": [{"name": "Red", "color": [213, 59, 49]}],
                        "parts": [{"name": "Base", "material": "Red", "shape": "mesh",
                                   "vertices": [[0, 0, 0], [600, 0, 0], [0, 400, 0], [0, 0, 500]],
                                   "triangles": [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]}],
                    }),
                    ("build_furniture", {
                        "name": "Round table", "catalogue": False,
                        "materials": [{"name": "Blue", "color": [40, 90, 196]}],
                        "parts": [
                            {"name": "Base", "material": "Blue", "shape": "cylinder",
                             "size": [400, 400, 440], "top_scale": .35},
                            {"name": "Top", "material": "Blue", "shape": "cylinder",
                             "at": [-90, -90, 440], "size": [580, 580, 40]},
                        ],
                    }),
                )
            assert len(results) == 2 and results[0]["furniture"]["triangles"] == 4
            assert results[1]["furniture"]["catalogue_kind"] is None
            return self.reply("Both pieces are ready to review.")
        if prompt in ("build a chest", "recreate this piece with its finishes."):
            if not results:
                return self.calls(("build_furniture", chest(bool(images))))
            assembled = results[0]["furniture"]
            assert assembled["size_mm"] == [300, 300, 800] and assembled["catalogue_kind"]
            if len(results) == 1:
                return self.calls(("inspect_furniture", {"id": assembled["id"]}))
            assert len(results[1]["parts"]) == 9 and "swatch" not in json.dumps(results[1])
            assert results[1]["materials"][0]["photo_texture"] == bool(images)
            return self.reply("The four-drawer chest is ready to review. It measures **30 × 30 × 80 cm**.")
        if prompt == "open the bottom drawer":
            if not results:
                return self.calls(("get_project", {}))
            item = next(i for i in results[0]["items"] if i["assembled"])
            if len(results) == 1:
                return self.calls(("build_furniture", {"id": item["id"], "parts": [{"name": "Drawer 4", "extension": 152}]}))
            assert results[1]["furniture"]["size_mm"] == [300, 450, 800]
            assert results[1]["furniture"]["id"] == item["id"]
            return self.reply("The bottom drawer is now open. Allow **45 cm** of depth.")
        if prompt == "use the picture":
            assert images
            return self.reply("What is the width of the plan?")
        if prompt == "parallel floor":
            if not results:
                reads = [("list_catalog", {"offset": n, "limit": 1}) for n in range(17)]
                return self.calls(*reads, ("create_apartment", {"bedrooms": 2}))
            assert len(results) == 18 and len(results[-1]["floor"]["rooms"]) == 6
            return self.reply("The apartment is ready.")
        if prompt in ("reply budget", "call budget"):
            if not results:
                return self.calls(("create_apartment", {"bedrooms": 2}))
            size = 1 if prompt == "reply budget" else 32
            return self.calls(*[("list_catalog", {"offset": len(results) + n, "limit": 1}) for n in range(size)])
        showcase = prompt == "create a furnished two-bedroom apartment of 65 square metres."
        if showcase or prompt in ("t3", "oui", "long turn", "live", "live failure"):
            if prompt == "oui":
                assert "65 m²" in messages[question - 1]["content"]
            if prompt == "long turn" and len(results) < 17:
                return self.calls(("list_catalog", {"offset": len(results), "limit": 1}))
            if not results or prompt == "long turn" and len(results) == 17:
                return self.calls(("create_apartment", {
                    "bedrooms": 2, "area_m2": 65, "furnished": True,
                    "names": (["Living & kitchen", "Bedroom 1", "Bedroom 2", "Bathroom", "WC", "Hall"] if showcase else
                              ["Séjour et cuisine", "Chambre 1", "Chambre 2", "Salle de bains", "WC", "Entrée"]),
                }))
            assert results[-1]["floor"]["furniture"] >= 32 and not results[-1]["applied"]
            if showcase or prompt.startswith("live"):
                provider.unblock.wait(30)
            if prompt == "live failure":
                return self.respond(503, b'{"error":"private response text"}')
            if showcase:
                return self.reply("The 65 m² apartment is ready to review.")
            return self.reply("Le T3 de 65 m² est prêt à vérifier.")
        if prompt == "creer un t3 completement amenage":
            return self.reply("Je vous propose environ 65 m². Je pars sur cette base ?")
        if prompt in ("stall after edit", "stalled rejection", "disconnect after edit", "disconnect after rejection"):
            if not results:
                return self.calls(("propose_edits", {"commands": [{"op": "rename", "id": 20, "name": "Den"}]}))
            if prompt in ("stalled rejection", "disconnect after rejection") and len(results) == 1:
                return self.calls(("propose_edits", {"commands": [{"op": "delete", "id": 999999}]}))
            if prompt.startswith("disconnect"):
                return self.drop_stream()
            return self.calls(("get_project", {}))
        if prompt.startswith("continue the original"):
            assert "incomplete" in messages[question - 1]["content"].lower()
            if not results:
                return self.calls(("propose_edits", {"commands": [{"op": "rename", "id": 23, "name": "Seat"}]}))
            assert results[-1]["edits"] == 2
            return self.reply("The two edits are ready.")
        if prompt == "live revision":
            if not results:
                return self.calls(("create_apartment", {"replace": True, "bedrooms": 1, "furnished": False}))
            assert not results[-1]["applied"] and not results[-1]["floor"]["furniture"]
            provider.unblock.wait(30)
            return self.reply("One bedroom instead.")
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
