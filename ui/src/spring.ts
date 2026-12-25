/** SwiftUI's `spring(response:dampingFraction:)` as a CSS timing function and the time it takes to rest. */
export function spring(response: number, damping: number): { easing: string; duration: number } {
  const omega = (2 * Math.PI) / response;
  const at = (t: number) => {
    if (damping >= 1) return 1 - Math.exp(-omega * t) * (1 + omega * t);
    const wd = omega * Math.sqrt(1 - damping ** 2);
    return 1 - Math.exp(-damping * omega * t) * (Math.cos(wd * t) + ((damping * omega) / wd) * Math.sin(wd * t));
  };
  // Rest is where the envelope stays under a thousandth.
  const duration = Math.log(1000) / (Math.min(damping, 1) * omega);
  const steps = 40;
  const points = Array.from({ length: steps + 1 }, (_, i) => (i === steps ? 1 : +at((i / steps) * duration).toFixed(4)));
  return { easing: `linear(${points.join(',')})`, duration };
}

/** Publishes the named springs, so stylesheets use them like any other token. */
export function publishSprings() {
  const root = document.documentElement.style;
  const springs: Record<string, [number, number]> = { capsule: [0.44, 0.62], button: [0.44, 0.86], thumb: [0.28, 0.85] };
  for (const [name, [response, damping]] of Object.entries(springs)) {
    const { easing, duration } = spring(response, damping);
    root.setProperty(`--spring-${name}`, `${duration.toFixed(3)}s ${easing}`);
  }
}
