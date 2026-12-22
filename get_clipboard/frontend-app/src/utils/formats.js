/** How the formats of an item are shown to people. */
export const FORMATS = {
  text: {
    label: 'Plain text',
    title: 'The text without formatting',
    copyLabel: 'Copy plain text only',
    isEditable: true
  },
  html: {
    label: 'HTML',
    title: 'The formatted version that web pages and most editors use',
    copyLabel: 'Copy HTML source',
    isEditable: true
  },
  rtf: {
    label: 'Rich text',
    title: 'The formatted version that apps such as TextEdit use',
    copyLabel: 'Copy RTF source'
  },
  image: { label: 'Image', title: 'The copied image' },
  files: { label: 'Files', title: 'The copied files' }
}

/** Formats of an editor whose draft differs from what is stored. */
export const changedFormats = ({ drafts, originals }) =>
  Object.keys(drafts).filter(id => drafts[id] !== originals[id])
