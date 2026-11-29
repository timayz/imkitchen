import { type RecipeSummary, imageUrl } from '../lib/api/recipes.js';
import { recipeMeta } from '../lib/recipe-text.js';
import './RecipeCard.css';

/**
 * A recipe as a list shows it: its picture, large, over its title and its
 * time. One without a picture keeps its place: the first letter of its
 * title.
 */
export function RecipeCard({ recipe, onTap }: { recipe: RecipeSummary; onTap: () => void }) {
  return (
    <view
      id={`recipe-${recipe.id}`}
      className="pcard"
      accessibility-element={true}
      accessibility-label={recipe.title}
      accessibility-traits="button"
      bindtap={onTap}
    >
      {recipe.image ? (
        <image className="pcard__image" src={imageUrl(recipe.image.small)} mode="aspectFill" />
      ) : (
        <view className="pcard__blank">
          <text className="pcard__letter">{recipe.title.trim().charAt(0).toUpperCase()}</text>
        </view>
      )}
      <view className="pcard__body">
        <text className="pcard__title" text-maxline="2">
          {recipe.title}
        </text>
        <text className="rcard__meta">{recipeMeta(recipe)}</text>
      </view>
    </view>
  );
}
