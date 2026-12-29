import { Barcode, Camera, ChevronRight, PenLine, Search } from "lucide-react";
import { Link } from "react-router";

import { PageHeader } from "../../ui/PageHeader";

const ways = [
  { to: "barcode", title: "Barcode scannen", text: "Findet die genaue Pressung am schnellsten.", Icon: Barcode },
  { to: "foto", title: "Cover fotografieren", text: "Eine KI liest Interpret und Titel.", Icon: Camera },
  {
    to: "suche",
    title: "Nach Titel oder Genre suchen",
    text: "Auch ohne Interpret, um Neues zu finden.",
    Icon: Search,
  },
  { to: "manuell", title: "Manuell erfassen", text: "Für Platten, die keine Datenbank kennt.", Icon: PenLine },
];

export function AddPage() {
  return (
    <div className="stack narrow">
      <PageHeader title="Platte hinzufügen" />
      <ul className="ways">
        {ways.map(({ to, title, text, Icon }) => (
          <li key={to}>
            <Link to={to}>
              <Icon aria-hidden size={28} />
              <span>
                <span className="strong">{title}</span>
                <span className="soft">{text}</span>
              </span>
              <ChevronRight aria-hidden size={20} />
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}
