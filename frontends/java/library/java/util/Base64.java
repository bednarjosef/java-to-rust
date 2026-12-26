package library.java.util;

import java.nio.charset.StandardCharsets;

/** Bytes as a text of 64 different characters, four of them for each three bytes. */
public class Base64 {
    private static final String COMMON = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    private static final String FOR_URLS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    public static Encoder getEncoder() {
        return new Encoder(COMMON, true);
    }

    public static Encoder getUrlEncoder() {
        return new Encoder(FOR_URLS, true);
    }

    public static Decoder getDecoder() {
        return new Decoder(COMMON);
    }

    public static Decoder getUrlDecoder() {
        return new Decoder(FOR_URLS);
    }

    public static class Encoder {
        private final String digits;
        private final boolean padded;

        Encoder(String digits, boolean padded) {
            this.digits = digits;
            this.padded = padded;
        }

        public Encoder withoutPadding() {
            return new Encoder(digits, false);
        }

        public String encodeToString(byte[] bytes) {
            StringBuilder text = new StringBuilder();
            for (int i = 0; i < bytes.length; i += 3) {
                int left = bytes.length - i;
                int three = (bytes[i] & 0xff) << 16;
                if (left > 1) {
                    three |= (bytes[i + 1] & 0xff) << 8;
                }
                if (left > 2) {
                    three |= bytes[i + 2] & 0xff;
                }
                for (int digit = 0; digit < 4; digit++) {
                    if (digit <= left) {
                        text.append(digits.charAt(three >> 18 - 6 * digit & 63));
                    } else if (padded) {
                        text.append('=');
                    }
                }
            }
            return text.toString();
        }

        public byte[] encode(byte[] bytes) {
            return encodeToString(bytes).getBytes(StandardCharsets.UTF_8);
        }
    }

    public static class Decoder {
        private final String digits;

        Decoder(String digits) {
            this.digits = digits;
        }

        public byte[] decode(String text) {
            int length = text.length();
            while (length > 0 && text.charAt(length - 1) == '=') {
                length--;
            }
            if (length % 4 == 1) {
                throw new IllegalArgumentException("Last unit does not have enough valid bits");
            }
            byte[] bytes = new byte[length * 3 / 4];
            int bits = 0;
            int known = 0;
            int at = 0;
            for (int i = 0; i < length; i++) {
                char c = text.charAt(i);
                int digit = digits.indexOf(c);
                if (digit < 0) {
                    throw new IllegalArgumentException("Illegal base64 character " + Integer.toHexString(c));
                }
                bits = bits << 6 | digit;
                known += 6;
                if (known >= 8) {
                    known -= 8;
                    bytes[at++] = (byte) (bits >> known);
                }
            }
            return bytes;
        }

        public byte[] decode(byte[] text) {
            return decode(new String(text, StandardCharsets.UTF_8));
        }
    }
}
