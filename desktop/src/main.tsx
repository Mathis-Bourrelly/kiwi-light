import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import NodeEditor from "./nodes/NodeEditor";

// One frontend, two windows: the Nodes window is opened with the label
// "nodes" and gets the node editor instead of the console.
const isNodes = getCurrentWindow().label === "nodes";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isNodes ? <NodeEditor /> : <App />}</React.StrictMode>,
);
