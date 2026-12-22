import { invoke } from '@tauri-apps/api/core'

const MAX_SIDE = 1400
const KEEP_AS_IS = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']

/** Notes are at most 640px wide, so huge photos are scaled down before they are stored. */
async function shrink(file: Blob): Promise<Blob> {
  if (file.type === 'image/gif') return file
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height))
  if (scale === 1 && KEEP_AS_IS.includes(file.type) && file.size < 1_500_000) return file
  const canvas = new OffscreenCanvas(Math.round(bitmap.width * scale), Math.round(bitmap.height * scale))
  canvas.getContext('2d')!.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  return canvas.convertToBlob({ type: 'image/webp', quality: 0.9 })
}

export async function storeImage(file: Blob): Promise<string> {
  const blob = await shrink(file)
  if (blob.size > 10_000_000) throw new Error('Image is larger than 10 MB')
  const bytes = new Uint8Array(await blob.arrayBuffer())
  const id = await invoke<number>('save_image', bytes, { headers: { 'x-mime': blob.type } })
  return `http://noteimg.localhost/${id}`
}
