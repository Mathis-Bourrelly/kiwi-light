import { EFFECT_META, effectLabel, effectsByCategory } from "./effectDefaults";

interface Props {
  effects: string[];
  value: string;
  onChange: (effect: string) => void;
}

// A categorized effect selector (docs section 64: Basic/Movement/Energy/Color
// groups) that shows what each effect actually does, instead of a flat
// <select> of ~30 bare identifiers.
export default function EffectPicker({ effects, value, onChange }: Props) {
  const groups = effectsByCategory(effects);

  return (
    <div className="effect-select-block">
      <select className="effect-select" value={value} onChange={(e) => onChange(e.currentTarget.value)}>
        {groups.map(({ category, effects: names }) => (
          <optgroup key={category} label={category}>
            {names.map((name) => (
              <option key={name} value={name}>
                {effectLabel(name)}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
      {EFFECT_META[value] && <p className="effect-description">{EFFECT_META[value].description}</p>}
    </div>
  );
}
