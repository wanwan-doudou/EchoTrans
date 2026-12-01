import React from "react";

interface BrandMarkProps {
  size?: number;
}

/** EchoTrans 品牌矢量图标：与桌面图标一致的「海蓝青 × 暖琥珀双重回声弧线」 */
export const BrandMark: React.FC<BrandMarkProps> = ({ size = 22 }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
  >
    <path
      d="M20.5 18.5C27.4 10.6 39.4 9.8 47.4 16.7C55.4 23.6 56.2 35.6 49.3 43.6C46.3 47.1 42.3 49.2 38 49.9"
      stroke="#F5B324"
      strokeWidth="7.5"
      strokeLinecap="round"
    />
    <circle cx="35.5" cy="24.5" r="5.6" fill="#F5B324" />
    <path
      d="M43.5 45.5C36.6 53.4 24.6 54.2 16.6 47.3C8.6 40.4 7.8 28.4 14.7 20.4C17.7 16.9 21.7 14.8 26 14.1"
      stroke="#20B9D6"
      strokeWidth="7.5"
      strokeLinecap="round"
    />
    <circle cx="28.5" cy="39.5" r="5.6" fill="#20B9D6" />
  </svg>
);
