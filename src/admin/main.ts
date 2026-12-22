import { mount } from "svelte";
import "../lib/theme.css";
import "../lib/ui.css";
import "./admin.css";
import App from "./App.svelte";

mount(App, { target: document.getElementById("app")! });
