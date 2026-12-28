import { ChartNoAxesColumn, Disc3, Heart, Plus, UserRound } from "lucide-react";
import { Link, NavLink, Outlet } from "react-router";

const sections = [
  { to: "/", label: "Bibliothek", Icon: Disc3 },
  { to: "/hinzufuegen", label: "Hinzufügen", Icon: Plus },
  { to: "/wunschliste", label: "Wunschliste", Icon: Heart },
  { to: "/statistik", label: "Statistik", Icon: ChartNoAxesColumn },
];

export function AppShell() {
  return (
    <div className="shell">
      <main className="shell-main">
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
      </nav>
    </div>
  );
}
