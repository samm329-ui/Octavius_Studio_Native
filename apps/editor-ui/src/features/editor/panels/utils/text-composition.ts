/** Keep IME pre-edit text local until the composition has ended. */
export class TextCompositionSession {
	private composing = false;
	private completed: string | null = null;

	start(): void {
		this.composing = true;
		this.completed = null;
	}

	end(value: string, committed: string): string | null {
		this.composing = false;
		this.completed = value;
		return value === committed ? null : value;
	}

	change(value: string, committed: string): { draft?: string; commit?: string } {
		if (this.composing) return { draft: value };
		const completed = this.completed;
		this.completed = null;
		return value !== completed && value !== committed ? { commit: value } : {};
	}
}
