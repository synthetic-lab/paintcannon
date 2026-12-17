import { PaintCannon, type ButtonElement, type DivElement, type ProgramStatus } from "../main.ts";

const pc = new PaintCannon({
  programName: "paintcannon-demo",
  alternateScreen: true,
  captureMouse: true,
});

const root = pc.createElement("div");
root.style.display = "flex";
root.style.flexDirection = "column";
root.style.width = "100%";
root.style.padding = "1 2";
root.style.gap = 1;
root.style.color = "#e2e8f0";

function heading(label: string): void {
  const title = pc.createElement("div");
  title.style.fontWeight = "bold";
  title.appendChild(pc.createTextNode(label));
  root.appendChild(title);
}

function row(): DivElement {
  const actions = pc.createElement("div");
  actions.style.display = "flex";
  actions.style.flexWrap = "wrap";
  actions.style.gap = 1;
  root.appendChild(actions);
  return actions;
}

const lastReport = pc.createTextNode("No report sent");
let selected: ButtonElement | undefined;

function updateColor(element: ButtonElement, hovered = false): void {
  const color = selected === element ? "#047857" : hovered ? "#0e7490" : "#334155";
  element.style.backgroundColor = color;
  element.style.borderColor = color;
}

function button(parent: DivElement, label: string, report?: ProgramStatus): void {
  const element = pc.createElement("button");
  element.type = "button";
  element.style.border = "pill";
  element.style.padding = "0 1";
  element.style.cursor = "pointer";
  element.style.color = "white";
  element.appendChild(pc.createTextNode(label));
  updateColor(element);
  element.addEventListener("mouseenter", () => updateColor(element, true));
  element.addEventListener("mouseleave", () => updateColor(element));
  element.addEventListener("click", () => {
    if (report) {
      pc.programStatusOSC.set(report);
      lastReport.nodeValue = JSON.stringify(report);
    } else {
      pc.programStatusOSC.clear();
      lastReport.nodeValue = "Cleared";
    }
    const previous = selected;
    selected = element;
    if (previous) updateColor(previous);
    updateColor(element);
  });
  parent.appendChild(element);
}

heading("OSC 7501  /  Program status");
const states = row();
button(states, "Idle", { state: "idle" });
button(states, "Working", { state: "working", message: "Reading the codebase" });
button(states, "Blocked", { state: "blocked", message: "Waiting for input" });
button(states, "Done", { state: "done", message: "All tests passed" });
button(states, "Error", { state: "error", message: "Build failed" });
button(states, "Clear");

heading("Working  /  Progress");
const progressButtons = row();
for (const progress of [0, 25, 50, 75, 100]) {
  button(progressButtons, `${progress}%`, { state: "working", progress, message: "Running tests" });
}

heading("Blocked  /  Reason");
const reasons = row();
button(reasons, "Permission", { state: "blocked", kind: "permission", message: "Run cargo test?" });
button(reasons, "Question", { state: "blocked", kind: "question", message: "Which branch?" });
button(reasons, "Auth", { state: "blocked", kind: "auth", message: "Sign in to continue" });

heading("Last report");
const output = pc.createElement("div");
output.style.overflowWrap = "anywhere";
output.appendChild(lastReport);
root.appendChild(output);
pc.setRoot(root);
pc.addEventListener("keydown", event => {
  if (event.key === "q" || event.key === "Escape") pc.stop();
});
