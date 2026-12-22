import assert from 'node:assert/strict'
import { test } from 'node:test'
import { copyName } from './profile-name.ts'

test('a short name is kept', () => {
  assert.equal(copyName('Flat'), 'Flat copy')
  assert.equal(copyName('Tai nghe Ân'), 'Tai nghe Ân copy')
  assert.equal(copyName('Flat copy'), 'Flat copy copy')
})

test('a name is shortened only if the copy would be over 60 characters', () => {
  assert.equal(copyName('a'.repeat(55)), 'a'.repeat(55) + ' copy')
  assert.equal(copyName('a'.repeat(56)), 'a'.repeat(55) + ' copy')
  assert.equal(copyName('a'.repeat(60)), 'a'.repeat(55) + ' copy')
})

test('an emoji counts as one character and is not cut in half', () => {
  assert.equal(copyName('🎧'.repeat(55)), '🎧'.repeat(55) + ' copy')
  const long = copyName('🎧'.repeat(60))
  assert.equal(long, '🎧'.repeat(55) + ' copy')
  assert.equal([...long].length, 60)
})

test('no double space where the name was cut', () => {
  assert.equal(copyName('a'.repeat(54) + ' bcdef'), 'a'.repeat(54) + ' copy')
})
