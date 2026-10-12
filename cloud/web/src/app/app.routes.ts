import { inject } from "@angular/core";
import type { Routes } from "@angular/router";

import { AddMachinePage } from "./pages/add-machine.page";
import { ExtensionsPage } from "./pages/extensions.page";
import { HomePage } from "./pages/home.page";
import { MachinesPage } from "./pages/machines.page";
import { PairPage } from "./pages/pair.page";
import { SessionPage } from "./pages/session.page";
import { SettingsPage } from "./pages/settings.page";
import { SignInPage } from "./pages/sign-in.page";
import { ShellComponent } from "./shell/shell.component";
import { signedIn } from "./state/auth";
import { LayoutService } from "./state/layout";

export const routes: Routes = [
  { path: "sign-in", component: SignInPage, title: "Sign in · Orrery Cloud" },
  { path: "pair", component: PairPage, canMatch: [signedIn], title: "Pair a device · Orrery Cloud" },
  {
    path: "",
    component: ShellComponent,
    canMatch: [signedIn],
    children: [
      // The phone opens on its Home (sessions); a desktop on Machines.
      { path: "", pathMatch: "full", redirectTo: () => (inject(LayoutService).phone() ? "sessions" : "machines") },
      { path: "machines", component: MachinesPage, title: "Machines · Orrery Cloud" },
      { path: "machines/:id", component: MachinesPage, title: "Machines · Orrery Cloud" },
      { path: "sessions", component: HomePage, title: "Sessions · Orrery Cloud" },
      { path: "sessions/:machine/:session", component: SessionPage, title: "Session · Orrery Cloud" },
      { path: "extensions", component: ExtensionsPage, title: "Extensions & agents · Orrery Cloud" },
      { path: "add", component: AddMachinePage, title: "Add a machine · Orrery Cloud" },
      { path: "settings", component: SettingsPage, title: "Settings · Orrery Cloud" },
      { path: "**", redirectTo: "" },
    ],
  },
];
