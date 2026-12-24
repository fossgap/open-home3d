"""Search and store endpoints sharing one isolated test port, never credentials."""

import json

from chat_fixture import Handler, Provider, encode


# Separate store listings, including products that have no matching option
# at one end of the range. Deliberately keep the original mid-range URLs.
PRODUCTS = {
    "Woven rug": {
        "entry-level": ("rug-basic", "Flatweave rug, natural 260 × 185 cm", "Home Basics", 34.95),
        "mid-range": ("rug", "Flatweave rug 260 × 185 cm", "Local shop", 58.5),
        "premium": ("rug-wool", "Handwoven wool rug 260 × 185 cm", "Loom Studio", 219.),
    },
    "Lounge sofa": {
        "mid-range": ("sofa", "Three-seat sofa, linen", "Local shop", 88.5),
        "premium": ("sofa-oak", "Solid oak sofa, linen", "Atelier Oak", 925.),
    },
    "Coffee table": {"mid-range": ("table", "Compact oak table", "Local shop", 118.5)},
    "Armchair": {"mid-range": ("chair", "Wood armchair", "Local shop", 148.5)},
    "Floor lamp": {
        "entry-level": ("lamp-basic", "Black reading lamp", "Light House", 49.),
        "mid-range": ("lamp", "Reading lamp, black steel", "Local shop", 178.5),
    },
}


class Search(Handler):
    def do_GET(self):
        shop = self.server.provider
        shop.hits.append((self.path, self.headers.get("Authorization"), self.headers.get("Cookie")))
        # The sofa is a script-only page. The table conflicts with the
        # search price. Both are different from a corroborated price.
        prices = {"/" + slug: price for ranges in PRODUCTS.values()
                  for slug, _, _, price in ranges.values()}
        prices["/table"] = 301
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
        assert set(query) == {"market", "products", "tiers"} and query["market"] == shop.market, query
        assert query["tiers"] == shop.tiers, query["tiers"]
        rows = query["products"]
        assert 0 < len(rows) <= 4
        if shop.pause:
            shop.unblock.wait(timeout=12)
        offers, sources = [], [{"type": "url", "url": shop.origin + "/other"}]
        for local_id, row in enumerate(rows, 1):
            assert row["id"] == local_id
            product = row["product"]
            assert set(product) == {"name", "kind", "details", "unit"}, product
            shop.products.append(product)
            options = PRODUCTS.get(product["name"], {})
            for tier in query["tiers"]:
                if tier not in options:
                    continue
                slug, title, supplier, price = options[tier]
                url = shop.origin + "/" + slug
                if slug != "chair":  # An uncited URL must never be fetched or offered.
                    sources.append({"type": "url", "url": url + "?utm_source=fixture"})
                currency = "USD" if slug == "sofa" and "messages" in data else "EUR"
                offers.append({"id": local_id, "tier": tier, "country": shop.market["country"],
                               "unit": product["unit"], "title": title, "supplier": supplier,
                               "price": price, "currency": currency, "url": url})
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
        self.tiers = ["mid-range"]
        self.market = {"country": "BE", "city": "Brussels"}
        self.pause = False

    @property
    def origin(self):
        return f"http://127.0.0.1:{self.server.server_port}"
