import { DestroyRef, Directive, ElementRef, inject, signal } from '@angular/core';

/** Holds a card's animations until the card is on the screen, so one further
 *  down the page still plays when you scroll to it. Each card plays once. */
@Directive({
  selector: '.card, .hero',
  host: { '[class.waiting]': 'waiting()' },
})
export class RevealDirective {
  readonly waiting = signal('IntersectionObserver' in window);

  constructor() {
    if (!this.waiting()) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        this.waiting.set(false);
        observer.disconnect();
      },
      { rootMargin: '0px 0px -80px' },
    );
    observer.observe(inject<ElementRef<HTMLElement>>(ElementRef).nativeElement);
    inject(DestroyRef).onDestroy(() => observer.disconnect());
  }
}
