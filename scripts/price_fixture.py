"""Search and store endpoints sharing one isolated test port, never credentials."""

import json

from chat_fixture import Handler, Provider, encode


class Search(Handler):
    def do_GET(self):
        shop = self.server.provider
        shop.hits.append((self.path, self.headers.get("Authorization"), self.headers.get("Cookie")))
        # The sofa is a script-only page. The table conflicts with the
        # search price. Both are different from a corroborated price.
        prices = {"/rug": 58.5, "/table": 301, "/lamp": 178.5}
        if self.path == "/sofa":
            self.respond(200, b"<html><body></body></html>", "text/html")
        elif self.path in prices:
            self.respond(200, encode({"price": prices[self.path], "currency": "EUR"}))
        else:
            self.respond(404, b"{}")

    def query(self, data, payload, location):
        shop = self.server.provider
        assert data["stream"] is False
        assert location == shop.market
        query = json.loads(payload)
        assert set(query) == {"market", "products"} and query["market"] == shop.market, query
        rows = query["products"]
        assert 0 < len(rows) <= 4
        if shop.pause:
            shop.unblock.wait(timeout=12)
        products = {
            "Woven rug": ("rug", "Flatweave rug 260 × 185 cm", 58.5),
            "Lounge sofa": ("sofa", "Three-seat sofa, linen", 88.5),
            "Coffee table": ("table", "Compact oak table", 118.5),
            "Armchair": ("chair", "Wood armchair", 148.5),
            "Floor lamp": ("lamp", "Reading lamp, black steel", 178.5),
        }
        offers, sources = [], [{"type": "url", "url": shop.origin + "/other"}]
        for local_id, row in enumerate(rows, 1):
            assert row["id"] == local_id
            product = row["product"]
            assert set(product) == {"name", "kind", "details", "unit"}, product
            shop.products.append(product)
            if product["name"] not in products:
                continue
            slug, title, price = products[product["name"]]
            url = shop.origin + "/" + slug
            if slug != "chair":  # An uncited URL must never be fetched or offered.
                sources.append({"type": "url", "url": url + "?utm_source=fixture"})
            currency = "USD" if slug == "sofa" and "messages" in data else "EUR"
            offers.append({"id": local_id, "country": shop.market["country"], "unit": product["unit"],
                           "title": title, "supplier": "Local shop", "price": price, "currency": currency, "url": url})
        return json.dumps({"offers": offers}), sources

    def response_turn(self, data):
        assert data["store"] is False and data["tool_choice"] == "required"
        assert data["include"] == ["web_search_call.action.sources"]
        tool, = data["tools"]
        assert tool["type"] == "web_search" and tool["external_web_access"] is True
        location = tool["user_location"].copy()
        assert location.pop("type") == "approximate"
        content, urls = self.query(data, data["input"], location)
        self.respond(200, encode({"status": "completed", "output": [
            {"type": "web_search_call", "status": "completed", "action": {"type": "search", "sources": urls}},
            {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": content}]},
        ]}))

    def turn(self, data):
        system, user = data["messages"]
        assert (system["role"], user["role"]) == ("system", "user")
        assert "tools" not in data and "instructions" not in data
        location = data["web_search_options"]["user_location"]
        assert location["type"] == "approximate"
        content, urls = self.query(data, user["content"], location["approximate"])
        notes = [{"type": "url_citation", "url_citation": {"url": u["url"]}} for u in urls]
        message = {"role": "assistant", "content": content, "annotations": notes}
        self.respond(200, encode({"choices": [{"message": message, "finish_reason": "stop"}]}))


class PriceProvider(Provider):
    handler_class = Search

    def __init__(self):
        super().__init__()
        self.hits = []
        self.products = []
        self.market = {"country": "BE", "city": "Brussels"}
        self.pause = False

    @property
    def origin(self):
        return f"http://127.0.0.1:{self.server.server_port}"
