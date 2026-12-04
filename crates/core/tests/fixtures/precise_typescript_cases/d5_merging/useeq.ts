import only = require("./eq");
import def from "./def";
import anon from "./anon";
import { starred, renamed } from "./barrel";
export function go() { only(); def(); anon(); starred(); renamed(); }
