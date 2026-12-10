/** An error from a backend command: `brief` for the toast, `detail` for its fold-out, `message` the whole text. */
export interface ApiError { brief: string; detail?: string; message?: string }
