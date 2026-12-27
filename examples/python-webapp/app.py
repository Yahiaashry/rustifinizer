from flask import Flask, jsonify, render_template, request
from models import TaskStore
from utils import (
    calculate_completion_rate,
    format_timestamp,
    normalize_title,
    validate_priority,
)

app = Flask(__name__)
store = TaskStore()


@app.route("/", methods=["GET"])
def index():
    tasks = store.list_tasks()
    return render_template("index.html", tasks=tasks)


@app.route("/api/health", methods=["GET"])
def health():
    return jsonify(
        {
            "status": "ok",
            "service": "python-webapp",
            "timestamp": format_timestamp(),
        }
    )


@app.route("/api/tasks", methods=["GET"])
def get_tasks():
    tasks = store.list_tasks()
    return jsonify(
        {
            "tasks": [t.to_dict() for t in tasks],
            "count": len(tasks),
            "completion_rate": calculate_completion_rate(tasks),
        }
    )


@app.route("/api/tasks", methods=["POST"])
def create_task():
    payload = request.get_json(silent=True) or {}
    title = normalize_title(str(payload.get("title", "")))
    priority = validate_priority(str(payload.get("priority", "medium")))
    task = store.add_task(title=title, priority=priority)
    return jsonify(task.to_dict()), 201


if __name__ == "__main__":
    app.run(host="0.0.0.0", port=5000, debug=True)
