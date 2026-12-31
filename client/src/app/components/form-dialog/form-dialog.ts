import { Component, ElementRef, computed, effect, inject, signal, viewChild } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Observable } from 'rxjs';
import { Field, FormDialog, Forms } from '../../services/forms';
import { Store } from '../../services/store';

/** The one dialog every add and edit form in Aura uses. See Forms.dialog. */
@Component({
  selector: 'app-form-dialog',
  imports: [FormsModule],
  templateUrl: './form-dialog.html',
})
export class FormDialogComponent {
  readonly store = inject(Store);
  readonly forms = inject(Forms);
  private readonly element = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  readonly value = signal<Record<string, any>>({});
  readonly error = signal('');
  readonly busy = signal(false);
  readonly confirming = signal(false);
  /** What was just saved, while the form stays open for the next one. */
  readonly saved = signal('');

  constructor() {
    effect(() => {
      const form = this.forms.dialog();
      const dialog = this.element().nativeElement;
      if (form) {
        this.value.set({ ...form.value });
        this.error.set('');
        this.busy.set(false);
        this.confirming.set(false);
        this.saved.set('');
        if (!dialog.open) dialog.showModal?.();
      } else if (dialog.open) {
        dialog.close();
      }
    });
  }

  shown(field: Field): boolean {
    return field.when?.(this.value()) ?? true;
  }

  labelOf(field: Field): string {
    return typeof field.label === 'string' ? field.label : field.label(this.value());
  }

  set(key: string, value: unknown): void {
    this.value.update((current) => {
      const next = { ...current, [key]: value };
      return { ...next, ...this.forms.dialog()?.follow?.(key, next) };
    });
  }

  close(): void {
    this.forms.dialog.set(null);
  }

  save(): void {
    const form = this.forms.dialog();
    if (!form || this.busy()) return;
    for (const field of form.fields) {
      const optional =
        typeof field.optional === 'function' ? field.optional(this.value()) : field.optional;
      if (!this.shown(field) || optional) continue;
      const value = this.value()[field.key];
      const missing =
        field.type === 'number' ? typeof value !== 'number' : !String(value ?? '').trim();
      if (missing) {
        this.error.set(`${this.labelOf(field)} is missing.`);
        return;
      }
      if (field.key === 'amount' && value <= 0) {
        this.error.set('Enter an amount above 0.');
        return;
      }
    }
    const value = this.value();
    const saved = `${value['description']} is saved`;
    this.run(form.save(value), form.keep && (() => this.another(form, value, saved)));
  }

  readonly result = computed(() => this.forms.dialog()?.result?.(this.value()) ?? null);
  readonly warning = computed(() => this.forms.dialog()?.warn?.(this.value()) ?? null);

  remove(): void {
    const form = this.forms.dialog();
    if (form?.remove && !this.busy()) this.run(form.remove.run());
  }

  /** Empties the form for the next one, apart from what usually stays the same. */
  private another(form: FormDialog, value: Record<string, any>, saved: string): void {
    const kept = Object.fromEntries((form.keep ?? []).map((key) => [key, value[key]]));
    this.value.set({ ...form.value, ...kept });
    this.busy.set(false);
    this.saved.set(saved);
    this.element().nativeElement.querySelector<HTMLElement>('[data-key=description]')?.focus();
  }

  private run(action: Observable<unknown>, next?: () => void): void {
    this.busy.set(true);
    this.error.set('');
    this.saved.set('');
    action.subscribe({
      next: () => {
        if (next) next();
        else this.close();
        this.store.refresh();
      },
      error: (err) => {
        this.busy.set(false);
        this.error.set(
          typeof err.error === 'string' ? err.error : "That didn't save. Is the server running?",
        );
      },
    });
  }
}
