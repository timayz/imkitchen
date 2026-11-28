import './PhotoHeader.css';

export interface PhotoHeaderProps {
  /** Names the picture (`<id>-image`) and the title (`<id>-title`). */
  id: string;
  title: string;
  /** Where the picture is; without one the title stands alone. */
  image?: string;
  /** Said under the title, in passing. */
  meta?: string;
}

/** What a screen about one thing opens on: its picture, large, and its name. */
export function PhotoHeader({ id, title, image, meta }: PhotoHeaderProps) {
  return (
    <view className="photo">
      {image && <image id={`${id}-image`} className="photo__image" src={image} mode="aspectFill" />}
      <view className="photo__text">
        <text id={`${id}-title`} className="h1">
          {title}
        </text>
        {meta && <text className="muted">{meta}</text>}
      </view>
    </view>
  );
}
