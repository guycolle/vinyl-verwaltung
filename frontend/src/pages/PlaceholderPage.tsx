export function PlaceholderPage({ title }: { title: string }) {
  return (
    <div className="empty">
      <h1>{title}</h1>
      <p>Dieser Bereich ist noch nicht gebaut.</p>
    </div>
  );
}
