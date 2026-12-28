import assert from 'node:assert/strict'
import { test } from 'node:test'
import { newestOnly, type Answer } from './newest-only.ts'

/** A call that is answered by hand. */
function setup() {
  const sent: string[] = []
  const shown: Answer<string>[] = []
  let settle: { resolve: (value: string) => void; reject: (reason: string) => void }
  const requests = newestOnly((input: string) => {
    sent.push(input)
    return new Promise<string>((resolve, reject) => (settle = { resolve, reject }))
  })
  const later = () => new Promise((resolve) => setTimeout(resolve))
  return {
    sent,
    shown,
    requests,
    ask: (input: string) => requests.run(input, (answer) => shown.push(answer)),
    async answer(value: string) {
      settle.resolve(value)
      await later()
    },
    async fail(reason: string) {
      settle.reject(reason)
      await later()
    },
  }
}

test('one call at a time, and then only the newest', async () => {
  const { sent, shown, ask, answer } = setup()
  for (const input of ['a', 'b', 'c']) ask(input)
  assert.deepEqual(sent, ['a'])
  await answer('A')
  assert.deepEqual(sent, ['a', 'c'])
  // "a" was overtaken.
  assert.deepEqual(shown, [])
  await answer('C')
  assert.deepEqual(shown, [{ value: 'C' }])
  ask('d')
  await answer('D')
  assert.deepEqual(shown, [{ value: 'C' }, { value: 'D' }])
})

test('an error is an answer, and the next call still runs', async () => {
  const { shown, ask, answer, fail } = setup()
  ask('a')
  await fail('no')
  ask('b')
  await answer('B')
  assert.deepEqual(shown, [{ error: 'no' }, { value: 'B' }])
})

test('after a cancel nothing is answered or sent', async () => {
  const { sent, shown, requests, ask, answer } = setup()
  ask('a')
  ask('b')
  requests.cancel()
  await answer('A')
  assert.deepEqual([sent, shown], [['a'], []])
})

test('a request after a cancel waits for the call on its way', async () => {
  const { sent, shown, requests, ask, answer } = setup()
  ask('a')
  requests.cancel()
  ask('b')
  assert.deepEqual(sent, ['a'])
  await answer('A')
  await answer('B')
  assert.deepEqual([sent, shown], [['a', 'b'], [{ value: 'B' }]])
})
