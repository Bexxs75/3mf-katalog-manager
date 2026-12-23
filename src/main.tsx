import { UiSettingsGate, UiSettingsError } from './components/UiSettingsGate';
import { WebAuthGate } from './components/WebAuthGate';
import { PhoneNotice } from './components/PhoneNotice';
import { RuntimeEnvironmentProvider } from './hooks/useRuntimeEnvironment';
import { ModelLayoutProvider } from "./hooks/ModelLayoutContext";
import { PrintTechnologyProvider } from "./hooks/PrintTechnologyContext";
import { SlicerReportsProvider } from "./hooks/SlicerReportsContext";
import React, { lazy, Suspense, useEffect } from "react";
import { showAfterPaint } from "./lib/startup";
import ReactDOM from "react-dom/client";
import App from "./App";
import { LanguageProvider } from "./i18n/LanguageContext";
import { UiDensityProvider } from "./hooks/UiDensityContext";
import { DiagnosticsProvider } from "./diagnostics/DiagnosticsContext";
import { ErrorBoundary, CrashFallback } from "./diagnostics/ErrorBoundary";
import { installContextMenuGuard } from "./lib/contextMenuGuard";
import { installNumberInputWheelGuard } from "./lib/numberInputWheelGuard";
import { isModelPickerPage, isSettingsWindowPage } from "./lib/settingsEvents";
import "./styles/theme.css";

// The settings window loads this page too; its own code stays out of the browser build.
const SettingsWindowApp = import.meta.env.VITE_TARGET === 'web' ? () => null : lazy(() => import("./components/SettingsWindowApp"));
// So does the window that chooses the splitter's model.
const ModelPickerWindowApp = import.meta.env.VITE_TARGET === 'web' ? () => null : lazy(() => import("./components/splitter/ModelPickerWindowApp"));
const settingsWindow = isSettingsWindowPage();

installContextMenuGuard(document, import.meta.env.DEV);
installNumberInputWheelGuard(document);

function StartupReady() {
  useEffect(showAfterPaint, []);
  return null;
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <RuntimeEnvironmentProvider>
      <LanguageProvider>
        <UiDensityProvider>
          <UiSettingsError />
          <DiagnosticsProvider>
            <ErrorBoundary fallback={(reload) => <CrashFallback onReload={reload} />}>
              {settingsWindow
                ? <UiSettingsGate baseline={false}><PrintTechnologyProvider><SlicerReportsProvider><Suspense fallback={null}><SettingsWindowApp /></Suspense></SlicerReportsProvider></PrintTechnologyProvider></UiSettingsGate>
                : isModelPickerPage()
                ? <UiSettingsGate baseline={false}><Suspense fallback={null}><ModelPickerWindowApp /></Suspense></UiSettingsGate>
                : import.meta.env.VITE_TARGET === 'web'
                ? <PhoneNotice><WebAuthGate><UiSettingsGate><StartupReady /><PrintTechnologyProvider><ModelLayoutProvider><App /></ModelLayoutProvider></PrintTechnologyProvider></UiSettingsGate></WebAuthGate></PhoneNotice>
                : <UiSettingsGate><StartupReady /><PrintTechnologyProvider><SlicerReportsProvider><ModelLayoutProvider><App /></ModelLayoutProvider></SlicerReportsProvider></PrintTechnologyProvider></UiSettingsGate>}
            </ErrorBoundary>
          </DiagnosticsProvider>
        </UiDensityProvider>
      </LanguageProvider>
    </RuntimeEnvironmentProvider>
  </React.StrictMode>,
);
