"""The contract checker itself: it must catch what it's there to catch."""
from web.contract import INT, NULL, NUM, STR, Map, validate

SCHEMA = {"a": INT, "b?": STR, "c": [{"x": NUM}], "d": Map((STR, NULL))}


def test_fits():
    assert validate({"a": 1, "c": [{"x": 1.5}, {"x": 2}], "d": {"3.1": "x", "4": None}}, SCHEMA) == []


def test_extra_field():
    assert validate({"a": 1, "c": [], "d": {}, "new": 1}, SCHEMA) == ["$.new: not in the contract (add it to web/contract.py)"]


def test_missing_field():
    assert validate({"c": [], "d": {}}, SCHEMA) == ["$.a: missing"]


def test_wrong_types():
    problems = validate({"a": True, "b": 3, "c": [{"x": "1"}], "d": {"1": 2}}, SCHEMA)
    assert [p.split(":")[0] for p in problems] == ["$.a", "$.b", "$.c[0].x", "$.d['1']"]
