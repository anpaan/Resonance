export type Answer<T> = { value: T } | { error: string }

export interface NewestOnly<I, O> {
  /** `done` gets the answer, unless there is a newer request or `cancel` by then. */
  run(input: I, done: (answer: Answer<O>) => void): void
  /** Nobody waits for an answer any more. A call that is on its way still ends first. */
  cancel(): void
}

/**
 * For a slow `call` whose older answers are of no use: at most one is on its way, and of the
 * requests that come meanwhile only the newest is sent afterwards.
 */
export function newestOnly<I, O>(call: (input: I) => Promise<O>): NewestOnly<I, O> {
  /** The newest request, until it is answered. */
  let newest: { input: I; done: (answer: Answer<O>) => void } | null = null
  let running = false

  async function work(): Promise<void> {
    running = true
    try {
      while (newest) {
        const request = newest
        const answer: Answer<O> = await call(request.input).then(
          (value) => ({ value }),
          (reason) => ({ error: String(reason) }),
        )
        if (request !== newest) continue
        newest = null
        request.done(answer)
      }
    } finally {
      running = false
    }
  }

  return {
    run(input, done) {
      newest = { input, done }
      if (!running) void work()
    },
    cancel() {
      newest = null
    },
  }
}
