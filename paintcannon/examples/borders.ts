import { PaintCannon } from "../main.ts";

const pc = new PaintCannon({ alternateScreen: true, captureMouse: true, fps: 30 });

const root = pc.createElement("div");
root.style.display = "flex";
root.style.flexDirection = "column";
root.style.width = "100%";
root.style.height = "100%";
root.style.backgroundColor = "black";
pc.setRoot(root);

const title = pc.createElement("div");
title.style.height = 2;
title.style.borderBottom = "solid";
title.style.borderColor = "cyan";
title.appendChild(pc.createTextNode("Borders · Click to edit · F2 overlay · F3 toggle frame top"));

const comparison = pc.createElement("div");
comparison.style.display = "grid";
comparison.style.gridTemplateColumns = "1fr 1fr";
comparison.style.columnGap = 2;
comparison.style.marginBottom = 1;
comparison.style.flexShrink = 0;

const grid = pc.createElement("div");
grid.style.display = "grid";
grid.style.gridTemplateColumns = "1fr 1fr 1fr";
grid.style.gridAutoRows = "5";
grid.style.gap = "1";
grid.style.width = "100%";

root.appendChild(title);
root.appendChild(comparison);
root.appendChild(grid);

pc.transaction(() => {
  const bevel = composer("chunky-best-effort");
  const rounded = composer("rounded-best-effort");
  comparison.appendChild(bevel.panel);
  comparison.appendChild(rounded.panel);
  rounded.textarea.focus();

  const overlay = pc.createElement("div");
  overlay.style.position = "absolute";
  overlay.style.bottom = 0;
  overlay.style.right = 0;
  overlay.style.zIndex = 1;
  overlay.style.color = "#ffffff";
  overlay.style.backgroundColor = "#92400e";
  overlay.appendChild(pc.createTextNode("overlay"));
  overlay.style.visibility = "hidden";
  rounded.panel.appendChild(overlay);
  pc.addEventListener("keydown", event => {
    if (event.key === "F2") {
      overlay.style.visibility = overlay.style.visibility === "hidden" ? "visible" : "hidden";
    }
    if (event.key === "F3") {
      pc.transaction(() => {
        for (const { frame, header } of [bevel, rounded]) {
          const openTop = frame.style.borderTop !== "none";
          frame.style.borderTop = openTop ? "none" : frame.style.border;
          header.style.backgroundColor = openTop ? frame.style.backgroundColor : "default";
        }
      });
    }
  });

  grid.appendChild(box("solid", "solid", "green"));
  grid.appendChild(box("double", "double", "yellow"));
  grid.appendChild(box("heavy", "heavy", "red"));
  grid.appendChild(box("rounded", "rounded", "cyan"));
  grid.appendChild(box("chunky-rounded", "chunky-rounded", "green"));
  grid.appendChild(box("chunky", "chunky", "green"));
  grid.appendChild(box("chunky-best-effort", "chunky-best-effort", "green"));
  grid.appendChild(box("rounded-best-effort", "rounded-best-effort", "green"));
  grid.appendChild(box("ascii", "ascii", "white"));

  const mixed = pc.createElement("div");
  mixed.style.borderTop = "solid";
  mixed.style.borderRight = "double";
  mixed.style.borderBottom = "heavy";
  mixed.style.borderLeft = "rounded";
  mixed.style.borderColor = "magenta";
  mixed.style.backgroundColor = "blue";
  mixed.appendChild(pc.createTextNode("mixed per-side borders"));
  grid.appendChild(mixed);

  const pill = box("pill", "pill", "#38bdf8");
  pill.style.backgroundColor = "#38bdf8";
  pill.style.color = "black";
  pill.style.width = 10;
  pill.style.alignSelf = "start";
  pill.style.justifySelf = "start";
  pill.style.display = "flex";
  pill.style.justifyContent = "center";
  grid.appendChild(pill);
});

function composer(border: string) {
  const panel = pc.createElement("div");
  panel.style.position = "relative";
  panel.style.display = "flex";
  panel.style.flexDirection = "column";
  panel.style.minWidth = 0;
  const header = pc.createElement("div");
  header.style.height = 1;
  header.style.color = "#ffffff";
  header.appendChild(pc.createTextNode(border));

  const frame = pc.createElement("div");
  frame.style.border = border;
  frame.style.borderColor = "#64748b";
  frame.style.backgroundColor = "#64748b";

  const textarea = pc.createElement("textarea");
  textarea.style.border = border;
  textarea.style.borderColor = "#1e293b";
  textarea.style.backgroundColor = "#1e293b";
  textarea.style.color = "#f8fafc";
  textarea.style.width = "100%";
  textarea.style.height = 3;
  textarea.value = "Edit this message";
  textarea.cursorToEnd();

  frame.appendChild(textarea);
  panel.appendChild(header);
  panel.appendChild(frame);
  return { panel, header, frame, textarea };
}

function box(label: string, border: string, color: string) {
  const element = pc.createElement("div");
  element.style.border = border;
  element.style.borderColor = color;
  element.style.backgroundColor = "blue";
  element.appendChild(pc.createTextNode(label));
  return element;
}

function tick() {
  pc.requestAnimationFrame(tick);
}

tick();
