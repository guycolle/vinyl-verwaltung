import { PageHeader } from "../ui/PageHeader";

export function PlaceholderPage({ title }: { title: string }) {
  return (
    <div className="stack">
      <PageHeader title={title} />
      <p className="soft">Dieser Bereich folgt.</p>
    </div>
  );
}
