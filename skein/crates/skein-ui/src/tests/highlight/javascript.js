export function label(value) {
    if (value === null) return `missing // marker`; // fallback
    return value;
}
