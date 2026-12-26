interface Option<Value extends string> {
    value: Value;
    label: string;
}

interface Props<Value extends string> {
    label: string;
    options: Option<Value>[];
    value: Value;
    onChange: (value: Value) => void;
}

export default function Segmented<Value extends string>({ label, options, value, onChange }: Props<Value>) {
    return (
        <div className="segmented" role="radiogroup" aria-label={label}>
            {options.map((option) => (
                <button
                    key={option.value}
                    type="button"
                    role="radio"
                    aria-checked={option.value === value}
                    onClick={() => onChange(option.value)}
                >
                    {option.label}
                </button>
            ))}
        </div>
    );
}
