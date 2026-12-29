import json, os
S = os.path.join(os.path.dirname(os.path.abspath(__file__)), "samples")
SAMPLE = {f: open(os.path.join(S, f)).read() for f in os.listdir(S)}
def products(ps): return json.dumps([{"id": i, "name": n, "price_cents": p, "stock": s} for i, n, p, s in ps])
BIG_PS = [(i, f"Item {i:02d}", (13 - i) * 100 + 7, i % 3) for i in range(1, 13)]
BIG = {"products.json": products(BIG_PS)}
for i, n, p, s in BIG_PS:
    BIG[f"product-{i}.json"] = json.dumps({"id": i, "name": n, "price_cents": p, "stock": s, "description": f"Number {i}."})
C = []
def case(name, steps=(), route=None, files=SAMPLE, **kw):
    c = {"name": name, "steps": list(steps)}
    if route: c["route"] = route
    c["files"] = files
    c.update(kw); c.setdefault("see", [])
    C.append(c)
t = lambda f, v: f'type "{f}" "{v}"'
k = lambda b: f'click "{b}"'
BY_NAME5 = ["Coffee grinder", "Cup & saucer", "Kettle", "Mug", "Spoon"]
case("the list, by name", see=["7 products", "$1,299.50 · 2 in stock", "$12.50 · 4 in stock", "$24.50 · 3 in stock", "$7.99 · sold out", "$0.05 · 100 in stock"],
     buttons=["By name", "By price"] + BY_NAME5 + ["Show more"], no_button=["Tea towel", "Teapot", "Retry"], fields={"Search": ""}, not_see=["Loading products…"])
case("show more", [k("Show more")], see=["7 products", "$0.05 · 100 in stock", "$4.50 · 12 in stock", "$32.00 · 5 in stock"], buttons=BY_NAME5 + ["Tea towel", "Teapot"], no_button=["Show more"])
case("by price", [k("By price")], see=["$0.05 · 100 in stock", "$4.50 · 12 in stock", "$7.99 · sold out", "$12.50 · 4 in stock", "$24.50 · 3 in stock"],
     buttons=["Spoon", "Tea towel", "Mug", "Cup & saucer", "Kettle", "Show more"], no_button=["Teapot", "Coffee grinder"])
case("by price, then more", [k("By price"), k("Show more")], buttons=["Spoon", "Tea towel", "Mug", "Cup & saucer", "Kettle", "Teapot", "Coffee grinder"], no_button=["Show more"])
case("back to by name", [k("By price"), k("By name")], buttons=BY_NAME5 + ["Show more"])
TIES = {"products.json": products([(3, "b", 100, 1), (1, "B", 100, 1), (2, "a", 100, 1), (4, "A", 50, 1)])}
case("ties sort by name, then id", files=TIES, buttons=["a", "A", "B", "b"], see=["4 products"])
case("price ties sort by name, then id", [k("By price")], files=TIES, buttons=["A", "a", "B", "b"])
case("search ignores case and spaces", [t("Search", "  TEA ")], see=["2 products"], buttons=["Tea towel", "Teapot"], no_button=["Kettle", "Show more"])
case("one match", [t("Search", "grind")], see=["1 product", "$1,299.50 · 2 in stock"], buttons=["Coffee grinder"])
case("no match", [t("Search", "  zz z ")], see=['No products match "zz z"'], no_button=["Kettle", "Show more"], not_see=["0 products", "No products yet"])
case("search goes back to 5", [k("Show more"), t("Search", "item")], files=BIG, see=["12 products"], buttons=["Item 01", "Item 05", "Show more"], no_button=["Item 06"])
case("a sort click goes back to 5", [k("Show more"), k("By price")], files=BIG, buttons=["Item 12", "Item 08", "Show more"], no_button=["Item 07"])
case("show more twice shows all", [k("Show more"), k("Show more")], files=BIG, buttons=["Item 01", "Item 10", "Item 11", "Item 12"], no_button=["Show more"])
case("sort and count stay after a product", [k("By price"), k("Show more"), k("Item 05"), k("Back")], files=BIG,
     buttons=["By name", "By price", "Item 12", "Item 03", "Show more"], no_button=["Item 02"], address="#/")
case("the search stays after a product", [t("Search", "kettle"), k("Kettle"), k("Back")], see=["1 product"], buttons=["Kettle"], fields={"Search": "kettle"}, no_button=["Mug"])
case("a product from the list", [k("Cup & saucer")], see=["Cup & saucer", "$12.50 · 4 in stock", "Bone china."], buttons=["Back"], address="#/product/6", no_button=["By name"])
case("a product by its address", route="#/product/4", see=["Coffee grinder", "$1,299.50 · 2 in stock", "Burr grinder with 40 settings."], buttons=["Back"], not_see=["Loading product…"])
case("a sold out product", route="#/product/2", see=["Mug", "$7.99 · sold out", "Stoneware, holds 350 ml."])
case("Back opens the list", [k("Back")], route="#/product/1", see=["7 products"], buttons=["By name"], address="#/")
case("the back button", [k("Mug"), "back"], see=["7 products"], buttons=BY_NAME5, address="#/")
case("the back button to a product", [k("Mug"), k("Back"), "back"], see=["Mug", "$7.99 · sold out"], address="#/product/2")
case("a product file that is missing", route="#/product/42", see=["Could not load product (HTTP 404)"], buttons=["Back"])
bad1 = dict(SAMPLE); bad1["product-1.json"] = '{"id": 1, "name": "Kettle"}'
case("a product with missing fields", route="#/product/1", files=bad1, see=["Could not load product (bad data)"], buttons=["Back"], not_see=["Kettle"])
bad2 = dict(SAMPLE); bad2["product-3.json"] = 'Teapot!'
case("a product file that is not JSON", route="#/product/3", files=bad2, see=["Could not load product (bad data)"], buttons=["Back"])
case("a missing list", files={}, see=["Could not load products (HTTP 404)"], buttons=["Retry"], no_button=["By name", "By price"])
case("retry when it still fails", [k("Retry")], files={}, see=["Could not load products (HTTP 404)"], buttons=["Retry"])
case("a list that is not JSON", files={"products.json": '[{"id": 1,'}, see=["Could not load products (bad data)"], buttons=["Retry"])
case("a price that is a string", files={"products.json": '[{"id": 1, "name": "A", "price_cents": "12", "stock": 1}]'}, see=["Could not load products (bad data)"])
case("a product without stock", files={"products.json": '[{"id": 1, "name": "A", "price_cents": 12}]'}, see=["Could not load products (bad data)"])
case("an object instead of a list", files={"products.json": '{"products": []}'}, see=["Could not load products (bad data)"])
case("no products", files={"products.json": "[]"}, see=["No products yet"], buttons=["By name", "By price"], fields={"Search": ""}, not_see=["0 products"], no_button=["Retry"])
case("no products, whatever the search", [t("Search", "x")], files={"products.json": "[]"}, see=["No products yet"], not_see=['No products match "x"'])
case("other fields are ignored", files={"products.json": '[{"id": 9, "name": "Lamp", "price_cents": 1999, "stock": 1, "color": "red", "tags": ["a"]}]'}, see=["1 product", "$19.99 · 1 in stock"], buttons=["Lamp"])
case("prices", files={"products.json": products([(1, "a", 0, 1), (2, "b", 99, 1), (3, "c", 1000, 1), (4, "d", 100000000, 1), (5, "e", 12345678, 1)])},
     see=["$0.00 · 1 in stock", "$0.99 · 1 in stock", "$10.00 · 1 in stock", "$1,000,000.00 · 1 in stock", "$123,456.78 · 1 in stock"])
case("an unknown address shows the list", route="#/about", see=["7 products"], buttons=["By name"])
evil = {"products.json": products([(1, "<img src=x onerror=alert(1)>", 100, 1)]),
        "product-1.json": json.dumps({"id": 1, "name": "<img src=x onerror=alert(1)>", "price_cents": 100, "stock": 1, "description": "<script>alert(1)</script> & <b>bold</b>"})}
case("names and descriptions are text", [k("<img src=x onerror=alert(1)>")], files=evil, see=["<img src=x onerror=alert(1)>", "$1.00 · 1 in stock", "<script>alert(1)</script> & <b>bold</b>"], security=True)
json.dump({"cases": C}, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json"), "w"), indent=1, ensure_ascii=False)
print(len(C))
