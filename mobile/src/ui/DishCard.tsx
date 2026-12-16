import type { Plat } from '../lib/api/plats.js';
import { imageUrl } from '../lib/api/recipes.js';
import { recipesCount } from '../lib/recipe-text.js';
import { Tile } from './Tile.js';
import './RecipeCard.css';

/**
 * A dish as a list shows it: its name, how many recipes it is made of, and
 * the picture of the first of them that has one.
 */
export function DishCard({ plat, onTap }: { plat: Plat; onTap: () => void }) {
  const image = plat.recipes.find((recipe) => recipe.image)?.image;
  return (
    <view
      id={`dish-${plat.id}`}
      className="rcard"
      accessibility-element={true}
      accessibility-label={plat.name}
      accessibility-traits="button"
      bindtap={onTap}
    >
      <view className="rcard__picture">
        {image ? (
          <image className="rcard__image" src={imageUrl(image.small)} mode="aspectFill" />
        ) : (
          <Tile id={plat.id} />
        )}
      </view>
      <view className="rcard__body">
        <text className="rcard__title" text-maxline="2">
          {plat.name}
        </text>
        <text className="rcard__meta">{recipesCount(plat.recipes.length)}</text>
      </view>
      <text className="muted">›</text>
    </view>
  );
}
