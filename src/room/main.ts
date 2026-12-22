import { mount } from "svelte";
import "../lib/theme.css";
import "../lib/ui.css";
import "./room.css";
import App from "./App.svelte";

mount(App, { target: document.getElementById("app")! });
