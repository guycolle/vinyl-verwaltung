import { useState } from "react";

import { useShops } from "../../api/collection";
import { Field } from "../../ui/Field";

// Names carry a prefix, so no shop can be mistaken for one of the other choices.
const none = "none";
const another = "another";
const known = (name: string) => `known:${name}`;

type Props = {
  /** Empty without a shop. */
  value: string;
  onChange: (shop: string) => void;
};

/** Offers the shops of earlier purchases. A text field takes the name of a new one. */
export function ShopFields({ value, onChange }: Props) {
  const { data: earlier = [], isPending } = useShops();
  const [initial] = useState(value);
  const [wantsNew, setWantsNew] = useState(false);

  // The shop of the record is there at once, even while the list is loading.
  const shops = [...new Set([...earlier, initial])].filter(Boolean);
  const hasList = isPending || shops.length > 0;
  // A name that is not in the list was typed before the list arrived.
  const isNew = wantsNew || (value !== "" && !shops.includes(value));

  const nameInput = (label: string, className = "") => (
    <Field label={label} className={className}>
      {(control) => (
        <input
          {...control}
          autoFocus={hasList}
          autoComplete="off"
          maxLength={100}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
          }}
        />
      )}
    </Field>
  );

  if (!hasList) {
    return nameInput("Shop");
  }
  return (
    <>
      <Field label="Shop">
        {(control) => (
          <select
            {...control}
            value={isNew ? another : value ? known(value) : none}
            onChange={(event) => {
              const choice = event.target.value;
              setWantsNew(choice === another);
              onChange(shops.find((name) => known(name) === choice) ?? "");
            }}
          >
            <option value={none}>Keine Angabe</option>
            {shops.map((name) => (
              <option key={name} value={known(name)}>
                {name}
              </option>
            ))}
            <option value={another}>Neuer Shop …</option>
          </select>
        )}
      </Field>
      {isNew && nameInput("Name des neuen Shops", "form-wide")}
    </>
  );
}
