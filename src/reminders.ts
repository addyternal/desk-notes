/** Quick choices for a reminder set at `now`. */
export function presets(now: Date): [label: string, at: Date][] {
  const morning = (days: number) => {
    const d = new Date(now)
    d.setDate(d.getDate() + days)
    d.setHours(9, 0, 0, 0)
    return d
  }
  const hour = new Date(now.getTime() + 3_600_000)
  const toMonday = (8 - now.getDay()) % 7 || 7
  const list: [string, Date][] = [['In 1 hour', hour], ['Tomorrow 9:00', morning(1)]]
  // On Sunday "Monday" is tomorrow, which is already there.
  if (toMonday > 1) list.push(['Monday 9:00', morning(toMonday)])
  return list
}

/** Local time in the form a datetime-local input takes. */
export function inputValue(d: Date): string {
  const local = new Date(d.getTime() - d.getTimezoneOffset() * 60_000)
  return local.toISOString().slice(0, 16)
}
