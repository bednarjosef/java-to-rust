"""What Python's `statistics` computes for lists of ints and floats."""
import math


class StatisticsError(ValueError):
    pass


def mean(data):
    if not data:
        raise StatisticsError("mean requires at least one data point")
    return sum(data) / len(data)


def fmean(data):
    if not data:
        raise StatisticsError("fmean requires at least one data point")
    return sum(data) / len(data)


def median(data):
    data = sorted(data)
    n = len(data)
    if n == 0:
        raise StatisticsError("no median for empty data")
    if n % 2 == 1:
        return data[n // 2]
    return (data[n // 2 - 1] + data[n // 2]) / 2


def median_low(data):
    data = sorted(data)
    if not data:
        raise StatisticsError("no median for empty data")
    return data[(len(data) - 1) // 2]


def median_high(data):
    data = sorted(data)
    if not data:
        raise StatisticsError("no median for empty data")
    return data[len(data) // 2]


def mode(data):
    counts = {}
    for x in data:
        counts[x] = counts.get(x, 0) + 1
    if not counts:
        raise StatisticsError("no mode for empty data")
    return max(counts, key=counts.get)


def multimode(data):
    counts = {}
    for x in data:
        counts[x] = counts.get(x, 0) + 1
    most = max(counts.values(), default=0)
    return [x for x, n in counts.items() if n == most]


def _squares(data):
    """The sum of the squares of how far the values are from their mean."""
    middle = sum(data) / len(data)
    return sum([(x - middle) ** 2 for x in data])


def pvariance(data):
    if not data:
        raise StatisticsError("pvariance requires at least one data point")
    return _squares(data) / len(data)


def variance(data):
    if len(data) < 2:
        raise StatisticsError("variance requires at least two data points")
    return _squares(data) / (len(data) - 1)


def pstdev(data):
    return math.sqrt(pvariance(data))


def stdev(data):
    if len(data) < 2:
        raise StatisticsError("stdev requires at least two data points")
    return math.sqrt(_squares(data) / (len(data) - 1))
