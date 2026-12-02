// La configuración de electron-builder de la versión del relevo (ver relevo.mjs).
module.exports = async () => {
  const { relevoConfig } = await import('./relevo.mjs')
  return relevoConfig(require('../package.json').build)
}
