import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import Crash from "./Crash";
import "@fontsource/barlow-semi-condensed/latin-500.css";
import "@fontsource/barlow-semi-condensed/latin-600.css";
import "@fontsource/barlow-semi-condensed/latin-ext-500.css";
import "@fontsource/barlow-semi-condensed/latin-ext-600.css";
import "./theme.css";
import "./kinds.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Crash>
      <App />
    </Crash>
  </StrictMode>,
);
