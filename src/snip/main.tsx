import React from "react";
import ReactDOM from "react-dom/client";
import "../styles/tokens.css";
import "../styles/base.css";
import "../styles/snip.css";
import { SnipApp } from "./SnipApp";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <SnipApp />
  </React.StrictMode>,
);
