# QR connection flow

- Devices → Show my QR displays the current device card. The QR remains stable while its stored fields are unchanged and refreshes after a name change.
- Home → QR code opens the same own-device QR dialog as Devices. Cancel and Save appear in one right-aligned footer row.
- Home → Connect opens the image-import dialog. Choose Image opens the operating system's native image picker.
- Successful import closes the dialog, opens Devices → Connected and shows a success toast. Cancel leaves the dialog open; invalid images show an error toast.
- Connected cards survive application restarts. Online status requires a matching verified discovery result.
- Windows runtime verification is recorded separately. Other platforms remain owner-verified.
