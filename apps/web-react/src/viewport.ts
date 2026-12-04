import { useEffect, useState } from "react";

export const MOBILE_BREAKPOINT = 768;

export const isMobileWidth = (width: number) => width < MOBILE_BREAKPOINT;

/** The mobile sheet is a fraction of the real viewport height, measured on resize. */
export function sheetHeight(isMobile: boolean, open: boolean, viewportHeight: number): number {
  return isMobile ? (open ? Math.round(viewportHeight * 0.62) : 150) : 0;
}

export function useViewport() {
  const [size, setSize] = useState(() => ({
    width: typeof window === "undefined" ? 1280 : window.innerWidth,
    height: typeof window === "undefined" ? 900 : window.innerHeight,
  }));
  useEffect(() => {
    const onResize = () => setSize({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", onResize);
    // dvh changes on mobile browser chrome, which does not always fire resize.
    window.addEventListener("orientationchange", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("orientationchange", onResize);
    };
  }, []);
  return { ...size, isMobile: isMobileWidth(size.width) };
}
