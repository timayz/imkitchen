import { type RecipeSummary, imageUrl } from '../lib/api/recipes.js';
import { recipeMeta } from '../lib/recipe-text.js';
import './RecipeCard.css';

/** A recipe as a list shows it: its picture, its title, its time. */
export function RecipeCard({ recipe, onTap }: { recipe: RecipeSummary; onTap: () => void }) {
  return (
    <view
      id={`recipe-${recipe.id}`}
      className="rcard"
      accessibility-element={true}
      accessibility-label={recipe.title}
      accessibility-traits="button"
      bindtap={onTap}
    >
      <view className="rcard__picture">
        {recipe.image && (
          <image className="rcard__image" src={imageUrl(recipe.image.small)} mode="aspectFill" />
        )}
      </view>
      <view className="rcard__body">
        <text className="rcard__title" text-maxline="2">
          {recipe.title}
        </text>
        <text className="rcard__meta">{recipeMeta(recipe)}</text>
      </view>
      <text className="muted">›</text>
    </view>
  );
}
