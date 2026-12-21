const tauri = window.__TAURI__;
const note = document.getElementById("note");
document.getElementById("retry").focus();

document.getElementById("retry").addEventListener("click", async () => {
  if (!tauri || !tauri.core || !tauri.core.invoke) {
    note.textContent = "Reopen Murmur from the Start menu to try again.";
    return;
  }
  note.textContent = "Starting the engine again…";
  try {
    await tauri.core.invoke("retry_engine");
  } catch (error) {
    note.textContent = "That did not work. Reopen Murmur from the Start menu.";
  }
});

document.getElementById("copy").addEventListener("click", async () => {
  const details = [
    "Murmur's engine is not answering.",
    "The window opened, the engine did not.",
    "Logs: dictate.log and dictate-engine.log in the temporary folder."
  ].join("\n");
  try {
    await navigator.clipboard.writeText(details);
    note.textContent = "Details copied.";
  } catch (error) {
    note.textContent = "The clipboard was refused. The logs are in the temporary folder.";
  }
});
