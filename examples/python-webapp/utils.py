from datetime import datetime, timezone
from typing import Iterable
from models import Task


VALID_PRIORITIES = ("low", "medium", "high")


def normalize_title(raw_title: str) -> str:
    cleaned = " ".join(raw_title.strip().split())
    return cleaned if cleaned else "Untitled Task"


def validate_priority(priority: str) -> str:
    lowered = priority.strip().lower()
    if lowered in VALID_PRIORITIES:
        return lowered
    return "medium"


def format_timestamp() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def calculate_completion_rate(tasks: Iterable[Task]) -> float:
    items = list(tasks)
    if not items:
        return 0.0
    done = sum(1 for task in items if task.completed)
    return round((done / len(items)) * 100.0, 2)
