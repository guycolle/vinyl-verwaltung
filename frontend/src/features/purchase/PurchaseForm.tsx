import { useId, useState } from "react";

import { useShops } from "../../api/collection";
import type { Condition } from "../../api/generated/Condition";
import type { Purchase } from "../../api/generated/Purchase";
import type { PurchaseInput } from "../../api/generated/PurchaseInput";
import { errorMessage } from "../../api/messages";
import { parsePrice, priceToInput, today } from "../../lib/format";
import { conditions } from "../../lib/labels";
import { Field } from "../../ui/Field";
import { showErrors } from "../../ui/focusInvalid";
import { Notice } from "../../ui/Notice";

const currencies = ["CHF", "EUR", "USD", "GBP"];

type Props = {
  /** Values of an existing record. A new one starts with today as the date. */
  initial?: Purchase;
  /** Start value for the note of a new record. */
  notes?: string | null;
  submitLabel: string;
  isPending: boolean;
  error: unknown;
  onSubmit: (purchase: PurchaseInput) => void;
};

export function PurchaseForm({ initial, notes: wishNotes, submitLabel, isPending, error, onSubmit }: Props) {
  const [date, setDate] = useState(initial ? (initial.purchase_date ?? "") : today());
  const [shop, setShop] = useState(initial?.shop ?? "");
  const [price, setPrice] = useState(priceToInput(initial?.price_cents ?? null));
  const [currency, setCurrency] = useState(initial?.currency ?? "CHF");
  const [media, setMedia] = useState<Condition | null>(initial?.media_condition ?? null);
  const [sleeve, setSleeve] = useState<Condition | null>(initial?.sleeve_condition ?? null);
  const [notes, setNotes] = useState(initial?.notes ?? wishNotes ?? "");
  const [showPriceError, setShowPriceError] = useState(false);
  const { data: shops = [] } = useShops();
  const shopsId = useId();

  const cents = parsePrice(price, currency);
  const priceError =
    showPriceError && cents === undefined ? "Gib einen Betrag wie 38.50 ein. Die Währung wählst du daneben." : undefined;

  return (
    <form
      className="form"
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        if (cents === undefined) {
          showErrors(event.currentTarget, () => {
            setShowPriceError(true);
          });
          return;
        }
        onSubmit({
          purchase_date: date || null,
          shop,
          price_cents: cents,
          currency,
          media_condition: media,
          sleeve_condition: sleeve,
          notes,
        });
      }}
    >
      <div className="form-row">
        <Field label="Kaufdatum">
          {(control) => (
            <input
              {...control}
              type="date"
              max={today()}
              value={date}
              onChange={(event) => {
                setDate(event.target.value);
              }}
            />
          )}
        </Field>
        <Field label="Shop">
          {(control) => (
            <>
              <input
                {...control}
                list={shopsId}
                autoComplete="off"
                maxLength={100}
                value={shop}
                onChange={(event) => {
                  setShop(event.target.value);
                }}
              />
              <datalist id={shopsId}>
                {shops.map((name) => (
                  <option key={name} value={name} />
                ))}
              </datalist>
            </>
          )}
        </Field>
      </div>
      <div className="form-row">
        <Field label="Preis" error={priceError}>
          {(control) => (
            <input
              {...control}
              inputMode="decimal"
              autoComplete="off"
              value={price}
              onChange={(event) => {
                setPrice(event.target.value);
              }}
              onBlur={() => {
                setShowPriceError(true);
              }}
            />
          )}
        </Field>
        <Field label="Währung">
          {(control) => (
            <select
              {...control}
              value={currency}
              onChange={(event) => {
                setCurrency(event.target.value);
              }}
            >
              {[...new Set([...currencies, currency])].map((code) => (
                <option key={code}>{code}</option>
              ))}
            </select>
          )}
        </Field>
      </div>
      <ConditionPicker label="Zustand der Platte" value={media} onChange={setMedia} />
      <ConditionPicker label="Zustand der Hülle" value={sleeve} onChange={setSleeve} />
      <Field label="Notiz">
        {(control) => (
          <textarea
            {...control}
            rows={3}
            maxLength={5000}
            value={notes}
            onChange={(event) => {
              setNotes(event.target.value);
            }}
          />
        )}
      </Field>
      {error !== null && error !== undefined && <Notice tone="error">{errorMessage(error)}</Notice>}
      <button type="submit" className="button button-primary" disabled={isPending}>
        {submitLabel}
      </button>
    </form>
  );
}

type PickerProps = {
  label: string;
  value: Condition | null;
  onChange: (value: Condition | null) => void;
};

/** Looks like the grade stickers in a record shop. */
function ConditionPicker({ label, value, onChange }: PickerProps) {
  const name = useId();
  const selected = conditions.find(({ grade }) => grade === value);
  return (
    <fieldset className="grades">
      <legend>
        {label}
        <span className="soft">{selected ? `: ${selected.name}` : ""}</span>
      </legend>
      <div>
        {conditions.map(({ grade, name: description }) => (
          <label key={grade} title={description}>
            <input
              type="radio"
              name={name}
              className="visually-hidden"
              checked={grade === value}
              onChange={() => {
                onChange(grade);
              }}
              onClick={() => {
                // A second click removes the grade.
                if (grade === value) {
                  onChange(null);
                }
              }}
            />
            <span className="grade">{grade}</span> <span className="visually-hidden">{description}</span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}
