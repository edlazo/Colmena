import { describe, expect, it } from 'vitest'
import { accountName, displayName, initials } from '../src/renderer/src/view/account'

describe('nombre de la cuenta', () => {
  it('"APELLIDO, NOMBRES" se muestra como "Nombres Apellido"', () => {
    expect(displayName('LAZO, ELIAS DEMIAN')).toBe('Elias Demian Lazo')
    expect(displayName('DE LA TORRE, MARÍA DEL CARMEN')).toBe('María del Carmen De la Torre')
    expect(displayName('PRUEBA ALUMNO')).toBe('Prueba Alumno')
  })

  it('sin nombre todavía, se muestra el usuario de MIeL', () => {
    expect(accountName({ status: 'signedIn', usuario: '40123456' })).toBe('40123456')
    expect(accountName({ status: 'signedIn', usuario: '40123456', nombre: 'PRUEBA, ALUMNO' })).toBe('Alumno Prueba')
  })

  it('las iniciales son de la primera y la última palabra', () => {
    expect(initials('Elias Demian Lazo')).toBe('EL')
    expect(initials('40123456')).toBe('40')
  })
})
