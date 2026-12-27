from dataclasses import dataclass, field
from typing import Dict, List, Optional


@dataclass
class Task:
    id: int
    title: str
    completed: bool = False
    priority: str = "medium"
    tags: List[str] = field(default_factory=list)

    def mark_done(self) -> None:
        self.completed = True

    def summary(self) -> str:
        state = "done" if self.completed else "open"
        return f"[{self.id}] {self.title} ({self.priority}, {state})"

    def to_dict(self) -> Dict[str, object]:
        return {
            "id": self.id,
            "title": self.title,
            "completed": self.completed,
            "priority": self.priority,
            "tags": list(self.tags),
        }


class TaskStore:
    def __init__(self) -> None:
        self.items: List[Task] = [
            Task(id=1, title="Audit legacy Python routes", completed=True, priority="high"),
            Task(id=2, title="Generate idiomatic Rust architecture", completed=False, priority="high"),
            Task(id=3, title="Verify 1-to-1 endpoint parity", completed=False, priority="medium"),
        ]
        self.next_id: int = 4

    def list_tasks(self) -> List[Task]:
        return list(self.items)

    def add_task(self, title: str, priority: str = "medium") -> Task:
        task = Task(id=self.next_id, title=title, completed=False, priority=priority)
        self.next_id += 1
        self.items.append(task)
        return task

    def find_by_id(self, task_id: int) -> Optional[Task]:
        for item in self.items:
            if item.id == task_id:
                return item
        return None
