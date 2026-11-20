// Runs in <head> before the stylesheet paints anything, so a forced theme
// shows from the first frame. A script file, since the CSP allows no inline
// script.
import { applyTheme, deviceStore, savedTheme } from "./theme";

applyTheme(savedTheme(deviceStore), document);
