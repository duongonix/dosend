import { expect, open, test } from "nsh/test";

test("opens the Transfers screen in the current locale", async () => {
  const app = await open(".");
  const english = app.texts().includes("Transfers");
  expect(app.texts()).toContain(english ? "Secure file sharing" : "Chia sẻ tệp an toàn");
  await app.press(english ? "Transfers" : "Truyền tệp");
  expect(app.texts()).toContain(english ? "Active transfers" : "Đang truyền");
});

test("opens the category picker and continues directly into text composition", async () => {
  const app = await open(".");
  const english = app.texts().includes("Transfers");
  await app.press(english ? "Send files" : "Gửi tệp");

  const categories = app.texts();
  expect(categories).toContain(english ? "Files" : "Tệp");
  expect(categories).toContain(english ? "Folders" : "Thư mục");
  expect(categories).toContain(english ? "Photos & Videos" : "Ảnh và video");
  expect(categories).toContain(english ? "Text & Clipboard" : "Văn bản và bảng nhớ tạm");
  expect(categories).not.toContain(english ? "Continue" : "Tiếp tục");

  await app.press(english ? "Text & Clipboard" : "Văn bản và bảng nhớ tạm");
  expect(app.texts()).toContain(
    english
      ? "Write a note, link or message to send."
      : "Viết ghi chú, liên kết hoặc tin nhắn để gửi.",
  );
});

test("switches language from Settings without leaving the screen", async () => {
  const app = await open(".");
  const english = app.texts().includes("Settings");
  await app.press(english ? "Settings" : "Cài đặt");
  await app.press(english ? "Language" : "Ngôn ngữ");
  await app.press(english ? "Tiếng Việt" : "English");
  expect(app.texts()).toContain(english ? "Cài đặt" : "Settings");
});
