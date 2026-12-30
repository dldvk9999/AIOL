"""The catalog file: one product per line, `<sku> <category> <price> <stock> <name>`."""
import money
from errors import ShopError
from text import content_lines, whole


class Product:
    def __init__(self, sku, category, price, stock, name):
        self.sku = sku
        self.category = category
        self.price = price  # cents
        self.stock = stock
        self.name = name


def parse_catalog(text):
    """Products by SKU, in file order. The name is the rest of the line, joined by single spaces."""
    products = {}
    for n, f in content_lines(text):
        if len(f) < 5:
            raise ShopError(n, "expected <sku> <category> <price> <stock> <name>")
        sku, category = f[0], f[1]
        price = money.parse(f[2])
        if price is None:
            raise ShopError(n, f"bad price {f[2]}")
        stock = whole(f[3], 6)
        if stock is None:
            raise ShopError(n, f"bad stock {f[3]}")
        if sku in products:
            raise ShopError(n, f"duplicate sku {sku}")
        products[sku] = Product(sku, category, price, stock, " ".join(f[4:]))
    return products
