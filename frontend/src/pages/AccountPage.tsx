import { errorMessage } from "../api/messages";
import { useLogout, useMe } from "../api/session";
import { Notice } from "../ui/Notice";
import { PageHeader } from "../ui/PageHeader";

export function AccountPage() {
  const { data: me } = useMe();
  const logout = useLogout();
  if (!me) {
    return null;
  }
  return (
    <div className="stack narrow">
      <PageHeader title="Konto" parent="/" />
      <div>
        <p className="strong">{me.display_name}</p>
        <p className="soft">{me.email}</p>
      </div>
      {logout.isError && <Notice tone="error">{errorMessage(logout.error)}</Notice>}
      <button
        type="button"
        className="button"
        disabled={logout.isPending}
        onClick={() => {
          logout.mutate();
        }}
      >
        Abmelden
      </button>
    </div>
  );
}
