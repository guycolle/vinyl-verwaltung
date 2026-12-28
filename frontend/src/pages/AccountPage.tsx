import { errorMessage } from "../api/messages";
import { useLogout, useMe } from "../api/session";
import { Notice } from "../ui/Notice";

export function AccountPage() {
  const { data: me } = useMe();
  const logout = useLogout();
  if (!me) {
    return null;
  }
  return (
    <div className="stack narrow">
      <h1>Konto</h1>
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
