import { ChartNoAxesColumn, Disc3, Heart, Plus, UserRound } from "lucide-react";
import { useRef } from "react";
import { Link, NavLink, Outlet } from "react-router";

import { version } from "../lib/version";
import { useReloadAfterUpdate } from "../pwa/updates";
import { useNewPage } from "./useNewPage";

const sections = [
  { to: "/", label: "Bibliothek", Icon: Disc3 },
  { to: "/hinzufuegen", label: "Hinzufügen", Icon: Plus },
  { to: "/wunschliste", label: "Wunschliste", Icon: Heart },
  { to: "/statistik", label: "Statistik", Icon: ChartNoAxesColumn },
];

export function AppShell() {
  const main = useRef<HTMLElement>(null);
  useNewPage(main);
  useReloadAfterUpdate();
  return (
    <div className="shell">
      <main ref={main} className="shell-main" tabIndex={-1}>
        <Link to="/konto" className="shell-account" aria-label="Konto">
          <UserRound aria-hidden size={20} />
        </Link>
        <Outlet />
      </main>
      <nav className="shell-nav" aria-label="Hauptnavigation">
        <ul>
          {sections.map(({ to, label, Icon }) => (
            <li key={to}>
              <NavLink to={to} end={to === "/"}>
                <span className="shell-nav-icon">
                  <Icon aria-hidden size={20} />
                </span>
                {label}
              </NavLink>
            </li>
          ))}
        </ul>
        {/* There is no room for it on a phone. The account page shows it everywhere. */}
        <p className="shell-version">Version {version}</p>
      </nav>
    </div>
  );
}
