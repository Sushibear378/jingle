const { invoke } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;
const { listen } = window.__TAURI__.event;

const dragHandle = document.getElementById("drag-handle");
const signedOutEl = document.getElementById("signed-out");
const signedInEl = document.getElementById("signed-in");
const signInBtn = document.getElementById("sign-in-btn");
const signOutBtn = document.getElementById("sign-out-btn");
const errorEl = document.getElementById("auth-error");
const taskListEl = document.getElementById("task-list");
const tasksMsgEl = document.getElementById("tasks-msg");

dragHandle.addEventListener("mousedown", async (e) => {
  if (e.button !== 0) return;
  try {
    await getCurrentWindow().startDragging();
  } catch (err) {
    console.error("startDragging failed", err);
  }
});

document.addEventListener("contextmenu", (e) => e.preventDefault());

function showStatus(status) {
  signedOutEl.classList.toggle("hidden", status.signed_in);
  signedInEl.classList.toggle("hidden", !status.signed_in);
}

function setMsg(text) {
  if (text) {
    tasksMsgEl.textContent = text;
    tasksMsgEl.classList.remove("hidden");
  } else {
    tasksMsgEl.classList.add("hidden");
  }
}

function startOfLocalDay(d) {
  const c = new Date(d);
  c.setHours(0, 0, 0, 0);
  return c;
}

function dueDescriptor(dueIso) {
  if (!dueIso) return { label: "—", cls: "none" };
  // Google Tasks returns due as "YYYY-MM-DDT00:00:00.000Z"; treat as a calendar date.
  const m = dueIso.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!m) return { label: "—", cls: "none" };
  const due = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  const today = startOfLocalDay(new Date());
  const diffDays = Math.round((due - today) / 86400000);
  if (diffDays < 0) {
    return {
      label: diffDays === -1 ? "Yesterday" : `${-diffDays}d ago`,
      cls: "overdue",
    };
  }
  if (diffDays === 0) return { label: "Today", cls: "today" };
  if (diffDays === 1) return { label: "Tomorrow", cls: "soon" };
  if (diffDays < 7) {
    return {
      label: due.toLocaleDateString(undefined, { weekday: "short" }),
      cls: "soon",
    };
  }
  return {
    label: due.toLocaleDateString(undefined, { month: "short", day: "numeric" }),
    cls: "upcoming",
  };
}

async function completeTask(li, taskId) {
  li.classList.add("completing");
  try {
    await invoke("complete_task", { taskId });
    li.remove();
    if (!taskListEl.children.length) setMsg("No tasks");
  } catch (err) {
    li.classList.remove("completing");
    setMsg(String(err));
    await refreshStatus();
  }
}

function renderTasks(tasks) {
  taskListEl.innerHTML = "";
  if (!tasks.length) {
    setMsg("No tasks");
    return;
  }
  setMsg("");
  const frag = document.createDocumentFragment();
  for (const t of tasks) {
    const li = document.createElement("li");
    const d = dueDescriptor(t.due);
    li.className = `task due-${d.cls}`;

    const check = document.createElement("button");
    check.type = "button";
    check.className = "task-check";
    check.setAttribute("aria-label", "Mark complete");
    check.addEventListener("click", () => completeTask(li, t.id));
    li.appendChild(check);

    const due = document.createElement("span");
    due.className = "task-due";
    due.textContent = d.label;
    li.appendChild(due);

    const title = document.createElement("button");
    title.type = "button";
    title.className = "task-title";
    title.textContent = t.title || "(untitled)";
    title.title = t.notes ? `${t.title}\n\n${t.notes}` : t.title || "";
    title.addEventListener("click", () => {
      invoke("open_task_editor", { taskId: t.id }).catch((err) =>
        setMsg(String(err)),
      );
    });
    li.appendChild(title);

    if (t.notes) {
      const badge = document.createElement("span");
      badge.className = "task-notes-badge";
      badge.setAttribute("aria-hidden", "true");
      li.appendChild(badge);
    }

    frag.appendChild(li);
  }
  taskListEl.appendChild(frag);
}

async function loadCached() {
  try {
    const tasks = await invoke("list_tasks");
    renderTasks(tasks);
  } catch (err) {
    setMsg(String(err));
  }
}

async function syncAndLoad() {
  setMsg("Syncing…");
  try {
    await invoke("sync_now");
  } catch (err) {
    setMsg(String(err));
    await refreshStatus();
    return;
  }
  await loadCached();
}

async function refreshStatus() {
  const status = await invoke("auth_status");
  showStatus(status);
  if (status.signed_in) {
    await loadCached();
    syncAndLoad();
  }
}

signInBtn.addEventListener("click", async () => {
  errorEl.textContent = "";
  signInBtn.disabled = true;
  signInBtn.textContent = "Waiting for browser…";
  try {
    const status = await invoke("sign_in");
    showStatus(status);
    syncAndLoad();
  } catch (err) {
    errorEl.textContent = String(err);
  } finally {
    signInBtn.disabled = false;
    signInBtn.textContent = "Sign in with Google";
  }
});

signOutBtn.addEventListener("click", async () => {
  try {
    await invoke("sign_out");
    taskListEl.innerHTML = "";
    setMsg("");
    await refreshStatus();
  } catch (err) {
    console.error(err);
  }
});

listen("tasks-updated", () => {
  loadCached();
});

listen("auth-required", () => {
  taskListEl.innerHTML = "";
  setMsg("");
  refreshStatus();
});

refreshStatus().catch((err) => {
  errorEl.textContent = String(err);
  signedOutEl.classList.remove("hidden");
});
