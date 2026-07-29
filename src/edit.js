const { invoke } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;
const { listen } = window.__TAURI__.event;

const win = getCurrentWindow();
const dragHandle = document.getElementById("drag-handle");
const form = document.getElementById("edit-form");
const titleEl = document.getElementById("edit-title");
const notesEl = document.getElementById("edit-notes");
const dueEl = document.getElementById("edit-due");
const msgEl = document.getElementById("edit-msg");
const saveBtn = document.getElementById("save-btn");

let taskId = window.__TASK_ID__;

dragHandle.addEventListener("mousedown", async (e) => {
  if (e.button !== 0 || e.target.closest("button")) return;
  try {
    await win.startDragging();
  } catch (err) {
    console.error("startDragging failed", err);
  }
});

document.addEventListener("contextmenu", (e) => e.preventDefault());

// Google Tasks stores due as an all-day RFC3339 timestamp; only the date part is meaningful.
function isoToDateInput(iso) {
  const m = iso && iso.match(/^(\d{4}-\d{2}-\d{2})/);
  return m ? m[1] : "";
}

function dateInputToIso(value) {
  return value ? `${value}T00:00:00.000Z` : null;
}

async function load(id) {
  taskId = id;
  msgEl.textContent = "";
  const task = await invoke("get_task", { taskId: id });
  if (!task) {
    msgEl.textContent = "Task not found.";
    return;
  }
  titleEl.value = task.title || "";
  notesEl.value = task.notes || "";
  dueEl.value = isoToDateInput(task.due);
  titleEl.focus();
  titleEl.select();
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  msgEl.textContent = "";
  saveBtn.disabled = true;
  try {
    await invoke("update_task", {
      taskId,
      title: titleEl.value,
      notes: notesEl.value,
      due: dateInputToIso(dueEl.value),
    });
    await win.close();
  } catch (err) {
    msgEl.textContent = String(err);
  } finally {
    saveBtn.disabled = false;
  }
});

document.getElementById("cancel-btn").addEventListener("click", () => win.close());
document.getElementById("close-btn").addEventListener("click", () => win.close());

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") win.close();
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) form.requestSubmit();
});

listen("load-task", (e) => {
  load(e.payload).catch((err) => (msgEl.textContent = String(err)));
});

load(taskId).catch((err) => (msgEl.textContent = String(err)));
