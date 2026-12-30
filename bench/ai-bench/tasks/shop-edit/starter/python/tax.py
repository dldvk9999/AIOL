"""Sales tax, in percent of what the customer pays for a line, by product category."""
import money

RATES = {"food": 5, "books": 0, "digital": 0}
DEFAULT_RATE = 10


def rate(category):
    return RATES.get(category, DEFAULT_RATE)


def tax(amount, category):
    return money.percent_round(amount, rate(category))
