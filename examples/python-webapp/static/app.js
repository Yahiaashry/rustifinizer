async function loadHealth() {
  const badge = document.getElementById("health-badge");
  try {
    const res = await fetch("/api/health");
    const data = await res.json();
    badge.textContent = `Service: ${data.status}`;
  } catch (err) {
    badge.textContent = "Service offline";
  }
}

async function loadTasks() {
  const list = document.getElementById("task-list");
  const countEl = document.getElementById("task-count");
  const rateEl = document.getElementById("completion-rate");

  const res = await fetch("/api/tasks");
  const data = await res.json();

  countEl.textContent = `${data.count} tasks`;
  rateEl.textContent = `${data.completion_rate}% complete`;
  list.innerHTML = "";

  for (const task of data.tasks || []) {
    const li = document.createElement("li");
    li.className = "task-item";
    li.innerHTML = `<span>${task.title}</span><span>${task.priority}</span>`;
    list.appendChild(li);
  }
}

document.getElementById("task-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const titleInput = document.getElementById("task-title");
  const prioritySelect = document.getElementById("task-priority");

  await fetch("/api/tasks", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      title: titleInput.value,
      priority: prioritySelect.value,
    }),
  });

  titleInput.value = "";
  await loadTasks();
});

loadHealth();
loadTasks();
