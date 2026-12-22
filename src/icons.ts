const svg = (body: string) =>
  `<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`

export const icons = {
  plus: svg('<path d="M8 3v10M3 8h10"/>'),
  close: svg('<path d="M4 4l8 8M12 4l-8 8"/>'),
  color: svg('<circle cx="8" cy="8" r="5.5"/><path d="M8 2.5v11a5.500 5.500 0 0 0 0-11z" fill="currentColor"/>'),
  manager: svg('<path d="M2.500 4h11M2.500 8h11M2.500 12h11"/>'),
  bell: svg('<path d="M4 11V7a4 4 0 0 1 8 0v4l1.200 1.200H2.800zM6.700 14h2.600"/>'),
  bullet: svg('<path d="M6 4h8M6 8h8M6 12h8M2.500 4h.01M2.500 8h.01M2.500 12h.01"/>'),
  ordered: svg('<path d="M7 4h7M7 8h7M7 12h7M2 3l1-.6V6M2 10.300c.4-.9 2-.7 1.700.4L2 13h2"/>'),
  task: svg('<rect x="2.500" y="2.500" width="11" height="11" rx="2"/><path d="M5.500 8l2 2 3.200-4"/>'),
  link: svg('<path d="M7 9a2.700 2.700 0 0 0 3.800 0l2-2A2.700 2.700 0 0 0 9 3.200l-.8.8M9 7a2.700 2.700 0 0 0-3.800 0l-2 2A2.700 2.700 0 0 0 7 12.800l.8-.8"/>'),
  image: svg('<rect x="2" y="3" width="12" height="10" rx="1.500"/><circle cx="5.500" cy="6.300" r="1"/><path d="M2.500 12l3.500-3 2 1.700L11 7.500l3 3"/>'),
  table: svg('<rect x="2" y="3" width="12" height="10" rx="1"/><path d="M2 6.500h12M2 9.800h12M8 3v10"/>'),
  rule: svg('<path d="M2 8h12"/>'),
}
