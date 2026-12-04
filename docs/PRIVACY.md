# SANA privacy

## Microphone and local speech

The microphone starts off. You can enable background wake listening in SANA settings. When enabled, SANA can listen for “Sana” while the window is hidden. The window and tray show when the microphone is active. Use **Pause listening** in the tray or settings to stop capture, or **Quit SANA** to close the app.

Wake detection, transcription, and speech playback run on this device. SANA processes microphone audio in memory and discards the buffers when it finishes or cancels the turn. It does not upload wake-listener audio or save background recordings. A spoken note or reminder is stored as text when you ask SANA to save it.

## ChatGPT and news

Online questions are off by default. **Continue with ChatGPT** opens OpenAI's sign-in page in your browser. Your consent authorizes a separate SANA registration. Windows DPAPI protects the credentials under the current Windows user account. SANA receives no ChatGPT conversation or memory access through this connection. [OpenAI sign-in and plan usage](https://developers.openai.com/siwc/token-sharing-open-source).

If you enable online questions, SANA shows the recognized text and asks you to approve sending it to OpenAI. It may include a short history of earlier online turns you approved. Local notes, reminder records, and file search results are excluded from that history. If your spoken question itself contains private details, review the displayed text before sending it. SANA requests streaming with server-side Responses storage disabled. OpenAI's service terms and data controls still apply. [OpenAI inference documentation](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference).

If you refresh the news or enable a startup briefing, SANA requests public headlines from its configured sources. These requests do not include speech or local records. SANA caches public entries and their retrieval time on this device. Opening a citation takes you to the source in your browser. Optional speech model downloads contact their listed distribution sources and verify the asset before use. [Speech asset licenses](../LICENSES.md).

## Files and saved data

Use the system folder picker to approve a local folder for read-only search. SANA searches file names and can open an approved folder in Explorer. It does not read or send file contents. Remove a folder from the approved list to stop searches there.

SANA keeps preferences, folder approvals, notes, reminders, approved online conversation history, and the local action audit in its app data. The SQLite audit records action types and times. Notes and conversations can contain whatever text you chose to save or send. Retention defaults to 30 days and applies to saved notes, completed reminders, conversation history, and audit records. It keeps pending reminders until they are delivered or cleared. You can clear data by category and export a JSON copy to a location you pick. The copy contains personal data and remains wherever you saved it until you delete it.

Switch off online questions to stop new inference requests. To revoke the SANA registration's ChatGPT plan authorization, disconnect it in ChatGPT settings. [Manage ChatGPT plan usage](https://chatgpt.com/settings/usage).
